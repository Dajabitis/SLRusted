using System.Collections;
using System.Reflection;

namespace UnityEngine;

/// <summary>The methods that Unity calls by their name.</summary>
internal enum Message { Awake, OnEnable, Start, FixedUpdate, Update, LateUpdate, OnDisable, OnDestroy }

/// <summary>When in a frame a coroutine goes on.</summary>
internal enum Moment { Update, Fixed, End }

public class Behaviour : Component
{
    private bool _enabled = true;
    public bool enabled
    {
        get => _enabled;
        set
        {
            _enabled = value;
            (this as MonoBehaviour)?.Follow();
        }
    }

    public bool isActiveAndEnabled => !Destroyed && enabled && gameObject.activeInHierarchy;
}

/// <summary>
/// A plugin's component. It gets Awake, OnEnable, Start, FixedUpdate, Update, LateUpdate, OnDisable and
/// OnDestroy. Nothing collides here, so OnTriggerEnter and the like never come.
/// </summary>
public class MonoBehaviour : Behaviour
{
    private static readonly int Messages = Enum.GetValues<Message>().Length;
    private static readonly Dictionary<Type, MethodInfo?[]> Methods = [];

    private Action?[]? _calls;
    private bool _isAwake, _isOn, _hasStarted;
    private readonly List<Coroutine> _coroutines = [];
    private readonly List<(string Method, float At, float Every)> _timers = [];
    private CancellationTokenSource? _destroyed;
    private string? _plugin;
    private string?[]? _names;

    internal static void Forget() => Methods.Clear();

    /// <summary>Cancelled when this is destroyed.</summary>
    public CancellationToken destroyCancellationToken
    {
        get
        {
            _destroyed ??= new CancellationTokenSource();
            if (Destroyed)
                _destroyed.Cancel();
            return _destroyed.Token;
        }
    }

    /// <summary>Wakes it, turns it on or turns it off, as its object now is.</summary>
    internal void Follow()
    {
        // The server's own components have nothing to run.
        if (Destroyed || Owner is not { } owner || GetType().Assembly == typeof(MonoBehaviour).Assembly)
            return;
        if (!_isAwake && owner.activeInHierarchy)
        {
            _isAwake = true;
            Scene.Add(this);
            Call(Message.Awake);
        }
        if (Destroyed || !_isAwake || _isOn == isActiveAndEnabled)
            return;
        _isOn = !_isOn;
        Call(_isOn ? Message.OnEnable : Message.OnDisable, true);
        if (!owner.activeInHierarchy)
            StopAllCoroutines();
    }

    /// <summary><c>Start</c>, before the first update.</summary>
    internal void Begin()
    {
        if (_hasStarted || !_isOn)
            return;
        _hasStarted = true;
        Call(Message.Start);
    }

    private PluginMeter.Turn Measure(string method) => PluginMeter.Measure(_plugin ??= PluginMeter.NameOf(GetType()), method);

    /// <param name="always">Also when this is turned off.</param>
    internal void Call(Message message, bool always = false)
    {
        if (!_isOn && !always && message is not (Message.Awake or Message.OnDestroy))
            return;
        if (message > Message.Start && message < Message.OnDisable && !_hasStarted)
            return;
        if ((_calls ??= Find())[(int)message] is not { } call)
            return;
        try
        {
            using (Measure((_names ??= new string?[Messages])[(int)message] ??= $"{PluginMeter.Describe(GetType())}.{message}()"))
                call();
        }
        catch (Exception e) { Debug.Fail(this, message.ToString(), e); }
    }

    private Action?[] Find()
    {
        if (!Methods.TryGetValue(GetType(), out MethodInfo?[]? methods))
        {
            methods = new MethodInfo?[Messages];
            foreach (Message message in Enum.GetValues<Message>())
                methods[(int)message] = Method(message.ToString());
            Methods[GetType()] = methods;
        }
        return [.. methods.Select(method =>
            method is null ? null
            : method.ReturnType == typeof(void) ? method.CreateDelegate<Action>(this)
            : new Action(() =>
            {
                if (method.Invoke(this, null) is IEnumerator steps)
                    StartCoroutine(steps);
            }))];
    }

    /// <summary>Private ones of base classes too, which reflection leaves out by itself.</summary>
    private MethodInfo? Method(string name)
    {
        const BindingFlags Own = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly;
        for (Type type = GetType(); type != typeof(MonoBehaviour); type = type.BaseType!)
            if (type.GetMethod(name, Own, Type.EmptyTypes) is { } method)
                return method;
        return null;
    }

    internal override void End()
    {
        if (Destroyed)
            return;
        if (_isOn)
        {
            _isOn = false;
            Call(Message.OnDisable, true);
        }
        StopAllCoroutines();
        _timers.Clear();
        if (_isAwake)
            Call(Message.OnDestroy);
        base.End();
        _destroyed?.Cancel();
    }

    public Coroutine StartCoroutine(IEnumerator routine)
    {
        if (!isActiveAndEnabled && !gameObject.activeInHierarchy)
            throw new InvalidOperationException($"Coroutine couldn't be started because the game object '{name}' is inactive!");
        // One made in the server's own component runs too.
        if (!_isAwake)
        {
            _isAwake = true;
            Scene.Add(this);
        }
        Coroutine coroutine = new(routine);
        _coroutines.Add(coroutine);
        Step(coroutine);
        return coroutine;
    }

    public void StopCoroutine(Coroutine routine)
    {
        routine.IsDone = true;
        _coroutines.Remove(routine);
    }
    public void StopCoroutine(IEnumerator routine) => _coroutines.FindAll(one => one.Is(routine)).ForEach(StopCoroutine);
    public void StopAllCoroutines() => _coroutines.ToList().ForEach(StopCoroutine);

    internal void Continue(Moment moment)
    {
        if (moment == Moment.Update)
            RunTimers();
        if (_coroutines.Count == 0)
            return;
        foreach (Coroutine coroutine in _coroutines.ToArray())
            if (!coroutine.IsDone && coroutine.IsReady(moment))
                Step(coroutine);
    }

    private void Step(Coroutine coroutine)
    {
        try
        {
            using (Measure(coroutine.Name))
                coroutine.Step();
        }
        catch (Exception e)
        {
            coroutine.IsDone = true;
            Debug.Fail(this, "coroutine", e);
        }
        if (coroutine.IsDone)
            _coroutines.Remove(coroutine);
    }

    public void Invoke(string methodName, float time) => InvokeRepeating(methodName, time, 0);
    /// <param name="repeatRate">Seconds between the calls; 0 for one call.</param>
    public void InvokeRepeating(string methodName, float time, float repeatRate) => _timers.Add((methodName, Time.time + time, repeatRate));
    public void CancelInvoke() => _timers.Clear();
    public void CancelInvoke(string methodName) => _timers.RemoveAll(timer => timer.Method == methodName);
    public bool IsInvoking() => _timers.Count > 0;
    public bool IsInvoking(string methodName) => _timers.Exists(timer => timer.Method == methodName);

    private void RunTimers()
    {
        foreach (var timer in _timers.Where(timer => timer.At <= Time.time).ToArray())
        {
            // The one before may have cancelled it.
            if (!_timers.Remove(timer))
                continue;
            if (timer.Every > 0)
                _timers.Add(timer with { At = Mathf.Max(timer.At + timer.Every, Time.time) });
            try
            {
                if (Method(timer.Method) is { } method)
                    method.Invoke(this, null);
                else
                    Debug.LogError($"Trying to Invoke method: {GetType().Name}.{timer.Method} couldn't be called.");
            }
            catch (TargetInvocationException e) { Debug.Fail(this, timer.Method, e.InnerException ?? e); }
        }
    }
}

public class YieldInstruction;

public sealed class WaitForSeconds(float seconds) : YieldInstruction { internal float Seconds { get; } = seconds; }
public sealed class WaitForEndOfFrame : YieldInstruction;
public sealed class WaitForFixedUpdate : YieldInstruction;

public abstract class CustomYieldInstruction : IEnumerator
{
    public abstract bool keepWaiting { get; }
    public object? Current => null;
    public bool MoveNext() => keepWaiting;
    public virtual void Reset() { }
}

public class WaitForSecondsRealtime(float time) : CustomYieldInstruction
{
    private readonly float _until = Time.time + time;
    public override bool keepWaiting => Time.time < _until;
}

public sealed class WaitUntil(Func<bool> predicate) : CustomYieldInstruction { public override bool keepWaiting => !predicate(); }
public sealed class WaitWhile(Func<bool> predicate) : CustomYieldInstruction { public override bool keepWaiting => predicate(); }

public sealed class Coroutine : YieldInstruction
{
    /// <summary>The routine, and those it waits for on top.</summary>
    private readonly Stack<IEnumerator> _steps = [];
    private readonly IEnumerator _first;
    private object? _waitsFor;
    private float _until;

    internal Coroutine(IEnumerator routine)
    {
        _steps.Push(_first = routine);
        Name = PluginMeter.Describe((MemberInfo)routine.GetType());
    }

    internal string Name { get; }

    internal bool IsDone { get; set; }
    internal bool Is(IEnumerator routine) => ReferenceEquals(_first, routine);

    internal bool IsReady(Moment moment) => _waitsFor switch
    {
        WaitForEndOfFrame => moment == Moment.End,
        WaitForFixedUpdate => moment == Moment.Fixed,
        _ when moment != Moment.Update => false,
        WaitForSeconds => Time.time >= _until,
        Coroutine other => other.IsDone,
        _ => true,
    };

    internal void Step()
    {
        while (_steps.TryPeek(out IEnumerator? steps))
        {
            if (!steps.MoveNext())
            {
                (steps as IDisposable)?.Dispose();
                _steps.Pop();
                continue;
            }
            // It may have stopped itself.
            if (IsDone)
                return;
            _waitsFor = steps.Current;
            _until = Time.time + ((_waitsFor as WaitForSeconds)?.Seconds ?? 0);
            if (_waitsFor is not IEnumerator inner)
                return;
            _steps.Push(inner);
        }
        IsDone = true;
    }
}
