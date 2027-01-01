namespace SLForge.SDK.Plugin;

/// <summary>One queue per plugin instance/generation. Only immutable captured data should cross
/// threads; live SDK access takes place inside the synchronous owner callback. Not a sandbox.</summary>
internal sealed class OwnerQueue
{
    const int Capacity=64;
    readonly object gate=new();
    readonly Queue<Work> pending=new();
    bool stopped;
    internal bool HasPending { get { lock(gate) return !stopped && pending.Count!=0; } }

    // Internal lifecycle notifications have no external awaiter. Keep the same
    // capacity, ordering, unload and error reporting without a Task per callback.
    internal void Post(Action action)
    {
        ArgumentNullException.ThrowIfNull(action);
        if (MedkitStartPolicyPhase.IsActive) throw MedkitStartPolicyPhase.OwnerWorkRejected();
        lock (gate)
        {
            if (stopped) throw new InvalidOperationException("SLForge owner queue stopped");
            if (pending.Count >= Capacity) throw new InvalidOperationException("SLForge owner queue is full");
            pending.Enqueue(new(action, default, null));
        }
    }

    internal Task Enqueue(Action action,CancellationToken cancellation)
    {
        ArgumentNullException.ThrowIfNull(action);
        if (MedkitStartPolicyPhase.IsActive) return Task.FromException(MedkitStartPolicyPhase.OwnerWorkRejected());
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

    /// <summary>Executes the next runnable item. Pre-cancelled entries are discarded
    /// without counting as executed work. Returns true when an action ran; its
    /// exception (if any) is reported via <paramref name="error"/> and the task.</summary>
    internal bool DrainOne(out Exception? error)
    {
        error = null;
        while(true)
        {
            Work work;
            lock(gate)
            {
                if(stopped || pending.Count==0) return false;
                work=pending.Dequeue();
            }
            if(work.Cancellation.IsCancellationRequested)
            {
                work.Completion?.TrySetCanceled(work.Cancellation);
                continue;
            }
            try
            {
                using (MethodCosts.Measure(PluginCosts.IsMeasured ? MethodCosts.NameOf(work.Action) : null)) work.Action();
                work.Completion?.TrySetResult();
            }
            catch(Exception ex) { error = ex; work.Completion?.TrySetException(ex); }
            return true;
        }
    }

    internal bool DrainOne() => DrainOne(out _);

    // Owner-thread only. No plugin delegate is invoked by stopping; pending work is discarded.
    internal void Stop()
    {
        lock(gate)
        {
            stopped=true;
            while(pending.TryDequeue(out var work)) work.Completion?.TrySetCanceled();
        }
    }
    readonly record struct Work(Action Action, CancellationToken Cancellation, TaskCompletionSource? Completion);
}
