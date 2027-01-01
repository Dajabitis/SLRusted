namespace SLForge.SDK.Plugin;

/// <summary>One delay followed by one owner-queue entry. No extra event or game clock.</summary>
internal sealed class OwnerSchedule : IDisposable
{
    readonly CancellationTokenSource cancellation;
    readonly CancellationTokenRegistration generation;
    readonly object gate = new();
    bool stopping;
    bool cancelInProgress;
    bool complete;

    // The delay seam is internal so lifecycle tests can hold time and owner work separately.
    internal OwnerSchedule(OwnerQueue queue, CancellationToken lifetime, PluginLogger log,
        TimeSpan delay, Action action, bool repeat, Func<TimeSpan, CancellationToken, Task>? wait = null)
    {
        if (MedkitStartPolicyPhase.IsActive) throw MedkitStartPolicyPhase.OwnerWorkRejected();
        // Task.Delay truncates sub-millisecond intervals to a completed task.
        // A periodic retry after a full queue must still yield to the owner.
        var minimumPeriod = TimeSpan.FromMilliseconds(1);
        if (repeat && delay > TimeSpan.Zero && delay < minimumPeriod) delay = minimumPeriod;
        cancellation = new();
        var token = cancellation.Token;
        generation = lifetime.UnsafeRegister(static value => ((OwnerSchedule)value!).Dispose(), this);
        Completion = Run(queue, log, delay, action, repeat, wait ?? Task.Delay, token);
    }

    internal Task Completion { get; }

    async Task Run(OwnerQueue queue, PluginLogger log, TimeSpan delay, Action action, bool repeat,
        Func<TimeSpan, CancellationToken, Task> wait, CancellationToken token)
    {
        string kind = repeat ? "Periodic" : "Delayed";
        string? method = MethodCosts.NameOf(action);
        void Invoke()
        {
            // Claim this already-dequeued invocation versus Dispose. Do not
            // hold the lock while running plugin code: a started action may
            // finish, including when another thread is cancelling its timer.
            lock (gate)
            {
                if (stopping) return;
            }
            try
            {
                using (MethodCosts.Measure(method)) action();
            }
            catch (Exception error) { log.Error($"{kind} action failed: {error}"); }
        }

        try
        {
            while (!token.IsCancellationRequested)
            {
                await wait(delay, token).ConfigureAwait(false);
                var queued = queue.Enqueue(Invoke, token);
                try { await queued.ConfigureAwait(false); }
                catch (OperationCanceledException) when (queued.IsCanceled) { return; }
                catch (InvalidOperationException error)
                {
                    // Capacity stays bounded. A repeating timer may try again
                    // after the normal delay, never in an immediate retry loop.
                    log.Warn($"{kind} action was not queued: {error.Message}");
                }
                if (!repeat) return;
            }
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { }
        catch (Exception error) { log.Error($"{kind} scheduler failed: {error}"); }
        finally
        {
            // Do not wait on a lifetime callback that might be cancelling this wait.
            generation.Unregister();
            lock (gate)
            {
                complete = true;
                if (!cancelInProgress) cancellation.Dispose();
            }
        }
    }

    public void Dispose()
    {
        lock (gate)
        {
            if (complete || stopping) return;
            stopping = true;
            cancelInProgress = true;
        }

        // Cancellation can synchronously complete a delay. A reentrant finish
        // marks complete but leaves disposal to this finally.
        try { cancellation.Cancel(); }
        finally
        {
            lock (gate)
            {
                cancelInProgress = false;
                if (complete) cancellation.Dispose();
            }
        }
    }
}
