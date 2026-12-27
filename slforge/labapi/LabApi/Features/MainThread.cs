using System.Collections.Concurrent;

namespace LabApi.Features;

/// <summary>What Unity does for <c>await</c>: what comes after it runs on the server's thread again.</summary>
internal sealed class MainThread : SynchronizationContext
{
    private static readonly MainThread Instance = new();
    private static readonly ConcurrentQueue<(SendOrPostCallback Call, object? State)> Waiting = [];

    public override void Post(SendOrPostCallback d, object? state) => Waiting.Enqueue((d, state));
    public override void Send(SendOrPostCallback d, object? state) =>
        throw new NotSupportedException("The server's thread cannot be waited for");
    public override SynchronizationContext CreateCopy() => this;

    /// <summary>Starts work whose awaits come back here.</summary>
    internal static void Start(Action work)
    {
        SynchronizationContext? outer = Current;
        SetSynchronizationContext(Instance);
        try { work(); }
        finally { SetSynchronizationContext(outer); }
    }

    internal static Task Run(Action action, CancellationToken cancellation)
    {
        TaskCompletionSource done = new(TaskCreationOptions.RunContinuationsAsynchronously);
        Instance.Post(_ =>
        {
            if (cancellation.IsCancellationRequested)
            {
                done.TrySetCanceled(cancellation);
                return;
            }
            try
            {
                action();
                done.TrySetResult();
            }
            catch (Exception e) { done.TrySetException(e); }
        }, null);
        return done.Task;
    }

    /// <summary>Once a frame. What these cause waits for the next one.</summary>
    internal static void Update(Action<Exception> failed)
    {
        if (Waiting.IsEmpty)
            return;
        Start(() =>
        {
            for (int left = Waiting.Count; left > 0 && Waiting.TryDequeue(out var next); left--)
            {
                try { next.Call(next.State); }
                catch (Exception e) { failed(e); }
            }
        });
    }

    internal static void Forget() => Waiting.Clear();
}
