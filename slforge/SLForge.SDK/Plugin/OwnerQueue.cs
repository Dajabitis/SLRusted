namespace SLForge.SDK;

/// <summary>One queue per plugin instance/generation. Only immutable captured data should cross
/// threads; live SDK access takes place inside the synchronous owner callback. Not a sandbox.</summary>
internal sealed class OwnerQueue
{
    const int Capacity=64;
    readonly object gate=new();
    readonly Queue<Work> pending=new();
    bool stopped;
    internal bool HasPending { get { lock(gate) return !stopped && pending.Count!=0; } }

    internal Task Enqueue(Action action,CancellationToken cancellation)
    {
        ArgumentNullException.ThrowIfNull(action);
        if(cancellation.IsCancellationRequested) return Task.FromCanceled(cancellation);
        var completion=new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        lock(gate)
        {
            if(stopped) { completion.SetCanceled(); return completion.Task; }
            if(pending.Count>=Capacity) { completion.SetException(new InvalidOperationException("SLForge owner queue is full")); return completion.Task; }
            pending.Enqueue(new(action,cancellation,completion));
        }
        return completion.Task;
    }

    internal bool DrainOne()
    {
        Work work;
        lock(gate)
        {
            if(stopped || pending.Count==0) return false;
            work=pending.Dequeue();
        }
        if(work.Cancellation.IsCancellationRequested) work.Completion.TrySetCanceled(work.Cancellation);
        else
        {
            try { work.Action(); work.Completion.TrySetResult(); }
            catch(Exception error) { work.Completion.TrySetException(error); }
        }
        return true;
    }

    // Owner-thread only. No plugin delegate is invoked by stopping; pending work is discarded.
    internal void Stop()
    {
        lock(gate)
        {
            stopped=true;
            while(pending.TryDequeue(out var work)) work.Completion.TrySetCanceled();
        }
    }
    sealed record Work(Action Action,CancellationToken Cancellation,TaskCompletionSource Completion);
}
