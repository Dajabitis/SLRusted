using System.Collections.Concurrent;
using SLForge.SDK.Plugin;

internal static unsafe partial class Program
{
    static readonly TimeSpan ScheduleDeadline = TimeSpan.FromSeconds(5);

    sealed class ScheduleSteps
    {
        readonly ConcurrentQueue<TaskCompletionSource> pending = new();
        int delays;

        internal int Delays => Volatile.Read(ref delays);

        internal Task Delay(TimeSpan _, CancellationToken token)
        {
            var next = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
            pending.Enqueue(next);
            Interlocked.Increment(ref delays);
            return next.Task.WaitAsync(token);
        }

        internal void Advance()
        {
            if (!pending.TryDequeue(out var next))
                throw new InvalidOperationException("No scheduled delay to advance");
            next.SetResult();
        }
    }

    sealed class ScheduleProbe : Plugin
    {
        public override void OnEnabled() { }
        public override void OnDisabled() { }
        internal IDisposable Once(Action action) => RunOnce(TimeSpan.Zero, action);
    }

    static void CheckSchedule(Func<bool> condition, string message) =>
        Check(SpinWait.SpinUntil(condition, ScheduleDeadline), message);

    static void JoinSchedule(OwnerSchedule schedule) =>
        schedule.Completion.WaitAsync(ScheduleDeadline).GetAwaiter().GetResult();

    static void OwnerScheduleTests()
    {
        int calls = 0;
        var probe = new ScheduleProbe();
        using (var pending = probe.Once(() => calls++))
        {
            CheckSchedule(() => probe.OwnerWork.HasPending, "RunOnce posts to the owner queue");
            pending.Dispose();
            Check(!probe.OwnerWork.DrainOne() && calls == 0, "dispose RunOnce after posting skips callback");
        }
        using (probe.Once(() => calls++))
        {
            CheckSchedule(() => probe.OwnerWork.HasPending, "RunOnce can be posted again");
            Check(probe.OwnerWork.DrainOne() && calls == 1, "RunOnce acts only on owner drain");
            Check(!probe.OwnerWork.DrainOne(), "RunOnce is not repeated");
        }
        probe.OwnerWork.Stop();
        probe.CancelLifetime();

        var log = new PluginLogger(() => "schedule-test");
        TimeSpan FirstWait(TimeSpan requested, bool repeat)
        {
            // Observe the timer request without real timing or a busy retry loop.
            var steps = new ScheduleSteps();
            var observed = TimeSpan.MinValue;
            using var timer = new OwnerSchedule(new OwnerQueue(), default, log, requested,
                static () => { }, repeat, (delay, token) =>
                {
                    observed = delay;
                    return steps.Delay(delay, token);
                });
            timer.Dispose();
            JoinSchedule(timer);
            return observed;
        }

        var millisecond = TimeSpan.FromMilliseconds(1);
        var subMillisecond = TimeSpan.FromTicks(1);
        Check(FirstWait(subMillisecond, true) == millisecond, "periodic delay cannot truncate to zero");
        Check(FirstWait(millisecond, true) == millisecond, "minimum whole period is unchanged");
        Check(FirstWait(millisecond + subMillisecond, true) == millisecond + subMillisecond,
            "longer periods are passed through unchanged");
        Check(FirstWait(subMillisecond, false) == subMillisecond, "one-shot delay is unchanged");
        var queue = new OwnerQueue();
        var manual = new ScheduleSteps();
        int finished = 0;
        OwnerSchedule? running = null;
        using (running = new OwnerSchedule(queue, default, log, TimeSpan.FromSeconds(1), () =>
        {
            Task.Run(running!.Dispose).WaitAsync(ScheduleDeadline).GetAwaiter().GetResult();
            finished++;
        }, repeat: true, wait: manual.Delay))
        {
            manual.Advance();
            CheckSchedule(() => queue.HasPending, "owner can start before cancellation");
            Check(queue.DrainOne() && finished == 1, "an already running action can finish while another thread disposes");
            JoinSchedule(running);
            Check(manual.Delays == 1, "disposing a running repeating action stops the next timer");
        }
        manual = new ScheduleSteps();
        int owner = System.Environment.CurrentManagedThreadId;
        using (var repeating = new OwnerSchedule(queue, default, log, TimeSpan.FromMilliseconds(100), () =>
        {
            if (System.Environment.CurrentManagedThreadId != owner)
                throw new InvalidOperationException("scheduled action ran on wrong thread");
            if (++calls == 2) throw new InvalidOperationException("expected test callback failure");
        }, repeat: true, wait: manual.Delay))
        {
            Check(manual.Delays == 1, "periodic begins with a delay");
            manual.Advance();
            CheckSchedule(() => queue.HasPending, "period elapsed and owner work is pending");
            Check(manual.Delays == 1 && calls == 1, "stalled owner cannot accumulate timer waits or actions");
            Check(queue.DrainOne(out var error) && error is null && calls == 2,
                "faulting timed callback is reported without failing owner drain");
            CheckSchedule(() => manual.Delays == 2, "repeat waits again only after first owner callback");
            Check(!queue.HasPending, "next delay must elapse before a second action");
            manual.Advance();
            CheckSchedule(() => queue.HasPending, "periodic callback survives an earlier callback fault");
            Check(queue.DrainOne() && calls == 3, "second timed action runs once after a full new delay");
            CheckSchedule(() => manual.Delays == 3, "third period started");
            manual.Advance();
            CheckSchedule(() => queue.HasPending, "third period awaits owner");
            repeating.Dispose();
            Check(!queue.DrainOne() && calls == 3, "disposing repeating timer skips a queued callback");
            JoinSchedule(repeating);
            Check(manual.Delays == 3, "stopped timer never schedules another wait");
        }

        manual = new ScheduleSteps();
        using (var cancelled = new OwnerSchedule(queue, default, log, TimeSpan.FromSeconds(1),
                   () => calls++, repeat: false, wait: manual.Delay))
        {
            cancelled.Dispose();
            JoinSchedule(cancelled);
            Check(!queue.HasPending && calls == 3, "disposing before deadline cancels wait");
        }

        queue = new OwnerQueue();
        manual = new ScheduleSteps();
        for (int i = 0; i < 64; i++) queue.Post(() => { });
        using (var rejected = new OwnerSchedule(queue, default, log, TimeSpan.FromSeconds(1),
                   () => calls++, repeat: false, wait: manual.Delay))
        {
            manual.Advance();
            JoinSchedule(rejected);
            int drained = 0;
            while (queue.DrainOne()) drained++;
            Check(drained == 64 && calls == 3, "queue full drops a timed action without adding capacity");
        }

        queue = new OwnerQueue();
        manual = new ScheduleSteps();
        using var lifetime = new CancellationTokenSource();
        using (var retiring = new OwnerSchedule(queue, lifetime.Token, log, TimeSpan.FromSeconds(1),
                   () => calls++, repeat: true, wait: manual.Delay))
        {
            manual.Advance();
            CheckSchedule(() => queue.HasPending, "old generation has queued timer work");
            queue.Stop();
            lifetime.Cancel();
            JoinSchedule(retiring);
            Check(!queue.DrainOne() && calls == 3, "retirement drops queued timer work");
        }
        manual = new ScheduleSteps();
        using var stopped = new OwnerSchedule(new OwnerQueue(), lifetime.Token, log, TimeSpan.FromSeconds(1),
            () => calls++, repeat: true, wait: manual.Delay);
        JoinSchedule(stopped);
        Check(manual.Delays == 0 && calls == 3, "already retired generation never starts a timer");
    }
}
