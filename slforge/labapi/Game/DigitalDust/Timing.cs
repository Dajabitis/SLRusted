using System.Diagnostics;
using System.Reflection;
using UnityEngine;

namespace MEC;

public enum Segment
{
    Invalid = -1, Update, LateUpdate, SlowUpdate, RealtimeUpdate, EndOfFrame, FixedUpdate, LateFixedUpdate, ManualTimeframe,
}

public struct CoroutineHandle : IEquatable<CoroutineHandle>
{
    internal long Id;

    public readonly bool IsRunning => Timing.IsRunning(this);
    public readonly bool IsValid => Id != 0;
    public readonly bool Equals(CoroutineHandle other) => Id == other.Id;
    public override readonly bool Equals(object? other) => other is CoroutineHandle handle && Equals(handle);
    public override readonly int GetHashCode() => Id.GetHashCode();
    public static bool operator ==(CoroutineHandle a, CoroutineHandle b) => a.Id == b.Id;
    public static bool operator !=(CoroutineHandle a, CoroutineHandle b) => a.Id != b.Id;
}

/// <summary>
/// Coroutines on the server thread. A coroutine yields the <see cref="LocalTime"/> at which it goes
/// on. There is one update for every segment.
/// </summary>
public class Timing
{
    public const float WaitForOneFrame = float.NegativeInfinity;

    private sealed class Coroutine(long id, IEnumerator<float> steps, string? tag, MemberInfo code)
    {
        public readonly long Id = id;
        public readonly string? Tag = tag;
        public readonly IEnumerator<float> Steps = steps;
        public float Until = float.NegativeInfinity;
        public Func<bool>? Condition;
        public bool Paused, Ended, Running;
        private readonly string? _plugin = PluginMeter.NameOf(code);
        private readonly string _name = PluginMeter.Describe(code);

        public PluginMeter.Turn Measure() => PluginMeter.Measure(_plugin, _name);
    }

    private static readonly long Start = Stopwatch.GetTimestamp();
    private static readonly List<Coroutine> Active = [];
    private static readonly Dictionary<long, Coroutine> ById = [];
    private static long _lastId;
    private static float _updated;
    /// <summary>What the coroutine that is about to yield waits for.</summary>
    private static Func<bool>? _condition;

    /// <summary>Gets what a coroutine threw. That coroutine ends.</summary>
    internal static Action<Exception>? Failed;

    public static float LocalTime => (float)Stopwatch.GetElapsedTime(Start).TotalSeconds;
    public static float DeltaTime { get; private set; }

    internal static void Update()
    {
        float now = LocalTime;
        DeltaTime = now - _updated;
        UnityEngine.Time.NextFrame(DeltaTime);
        _updated = now;
        // Those started during the update have run their first step already.
        int count = Active.Count;
        for (int i = 0; i < count; i++)
        {
            Coroutine coroutine = Active[i];
            if (coroutine.Ended || coroutine.Paused || coroutine.Until > now)
                continue;
            if (coroutine.Condition is { } condition && !Try(condition, coroutine))
                continue;
            Step(coroutine);
        }
        Active.RemoveAll(coroutine => coroutine.Ended);
    }

    private static bool Try(Func<bool> condition, Coroutine coroutine)
    {
        try
        {
            using (coroutine.Measure())
                return condition();
        }
        catch (Exception e)
        {
            End(coroutine);
            Failed?.Invoke(e);
            return false;
        }
    }

    private static void Step(Coroutine coroutine)
    {
        _condition = null;
        coroutine.Condition = null;
        coroutine.Running = true;
        try
        {
            bool goesOn;
            using (coroutine.Measure())
                goesOn = coroutine.Steps.MoveNext();
            if (goesOn)
            {
                float until = coroutine.Steps.Current;
                // A NaN comes from the waits below.
                coroutine.Condition = float.IsNaN(until) ? _condition : null;
                coroutine.Until = float.IsNaN(until) ? float.NegativeInfinity : until;
            }
            else
            {
                End(coroutine);
            }
        }
        catch (Exception e)
        {
            End(coroutine);
            Failed?.Invoke(e);
        }
        finally
        {
            _condition = null;
            coroutine.Running = false;
            if (coroutine.Ended)
                Dispose(coroutine);
        }
    }

    private static void End(Coroutine coroutine)
    {
        if (coroutine.Ended)
            return;
        coroutine.Ended = true;
        ById.Remove(coroutine.Id);
        // One that ends itself is still inside its own step.
        if (!coroutine.Running)
            Dispose(coroutine);
    }

    private static void Dispose(Coroutine coroutine)
    {
        try { coroutine.Steps.Dispose(); }
        catch (Exception e) { Failed?.Invoke(e); }
    }

    public static CoroutineHandle RunCoroutine(IEnumerator<float> coroutine) => RunCoroutine(coroutine, Segment.Update, null!);
    public static CoroutineHandle RunCoroutine(IEnumerator<float> coroutine, string tag) => RunCoroutine(coroutine, Segment.Update, tag);
    public static CoroutineHandle RunCoroutine(IEnumerator<float> coroutine, Segment segment) => RunCoroutine(coroutine, segment, null!);
    public static CoroutineHandle RunCoroutine(IEnumerator<float> coroutine, Segment segment, string tag) =>
        Run(coroutine, tag, coroutine?.GetType());

    /// <param name="code">What of the plugin it runs.</param>
    private static CoroutineHandle Run(IEnumerator<float>? coroutine, string? tag, MemberInfo? code)
    {
        if (coroutine is null || code is null)
            return default;
        Coroutine started = new(++_lastId, coroutine, tag, code);
        Active.Add(started);
        ById.Add(started.Id, started);
        // Another coroutine can start this one before it yields its own wait.
        Func<bool>? waiting = _condition;
        Step(started);
        _condition = waiting;
        return new CoroutineHandle { Id = started.Id };
    }

    public static CoroutineHandle CallDelayed(float delay, Action action) => Run(Delayed(delay, action), null, action.Method);
    public static CoroutineHandle CallDelayed(float delay, Segment segment, Action action) => CallDelayed(delay, action);

    private static IEnumerator<float> Delayed(float delay, Action action)
    {
        yield return WaitForSeconds(delay);
        action();
    }

    public static CoroutineHandle CallPeriodically(float timeframe, float period, Action action, Action? onDone = null) =>
        Run(Periodic(timeframe, period, action, onDone), null, action.Method);
    public static CoroutineHandle CallContinuously(float timeframe, Action action, Action? onDone = null) =>
        Run(Periodic(timeframe, 0, action, onDone), null, action.Method);

    private static IEnumerator<float> Periodic(float timeframe, float period, Action action, Action? onDone)
    {
        float end = LocalTime + timeframe;
        while (LocalTime <= end)
        {
            action();
            yield return period > 0 ? WaitForSeconds(period) : WaitForOneFrame;
        }
        onDone?.Invoke();
    }

    public static float WaitForSeconds(float waitTime) => LocalTime + (float.IsNaN(waitTime) ? 0 : waitTime);
    public static float WaitUntilTrue(Func<bool> evaluatorFunc)
    {
        _condition = evaluatorFunc;
        return float.NaN;
    }
    public static float WaitUntilFalse(Func<bool> evaluatorFunc) => WaitUntilTrue(() => !evaluatorFunc());
    public static float WaitUntilDone(CoroutineHandle otherCoroutine) => WaitUntilTrue(() => !IsRunning(otherCoroutine));
    public static float WaitUntilDone(IEnumerator<float> newCoroutine) => WaitUntilDone(RunCoroutine(newCoroutine));

    public static bool IsRunning(CoroutineHandle handle) => ById.TryGetValue(handle.Id, out Coroutine? found) && !found.Paused;
    public static bool IsAliveAndPaused(CoroutineHandle handle) => ById.TryGetValue(handle.Id, out Coroutine? found) && found.Paused;

    private static int Each(Func<Coroutine, bool> which, Action<Coroutine> action)
    {
        Coroutine[] matches = [.. ById.Values.Where(which)];
        foreach (Coroutine coroutine in matches)
            action(coroutine);
        return matches.Length;
    }

    public static int KillCoroutines() => Each(_ => true, End);

    /// <summary>Ends them all, when the plugins go. No update comes any more that would drop the ended ones.</summary>
    internal static void Clear()
    {
        KillCoroutines();
        Active.Clear();
        _condition = null;
    }

    public static int KillCoroutines(CoroutineHandle handle)
    {
        if (!ById.TryGetValue(handle.Id, out Coroutine? found))
            return 0;
        End(found);
        return 1;
    }
    public static int KillCoroutines(params CoroutineHandle[] handles) => handles.Sum(KillCoroutines);
    public static int KillCoroutines(string tag) => Each(coroutine => coroutine.Tag == tag, End);

    public static int PauseCoroutines(CoroutineHandle handle) => Each(coroutine => coroutine.Id == handle.Id, coroutine => coroutine.Paused = true);
    public static int ResumeCoroutines(CoroutineHandle handle) => Each(coroutine => coroutine.Id == handle.Id, coroutine => coroutine.Paused = false);
}
