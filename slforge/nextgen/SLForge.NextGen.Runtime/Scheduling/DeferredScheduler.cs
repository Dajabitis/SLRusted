using System;
using System.Collections.Generic;
using System.Threading;
using SLForge.NextGen.Runtime.Lifecycle;

namespace SLForge.NextGen.Runtime.Scheduling;

/// <summary>
/// Report of one <see cref="DeferredScheduler.RunDue"/> pass. The counters are
/// disjoint: every callback whose work was due is either executed, cancelled
/// (already not pending), or rejected for exactly one staleness reason.
/// </summary>
public readonly record struct DeferredRunResult(
    int Executed,
    int Cancelled,
    int StaleGeneration,
    int StaleEpoch,
    int InvalidToken,
    long NextDueTick,
    IReadOnlyList<DeferredFault> Faults)
{
    /// <summary>An empty result with no pending work.</summary>
    public static DeferredRunResult Empty => new(0, 0, 0, 0, 0, -1, Array.Empty<DeferredFault>());
}

/// <summary>An exception thrown by a scheduled callback; recorded and isolated.</summary>
public sealed record DeferredFault(long HandleId, string? Label, Exception Exception);

/// <summary>
/// Deterministic deferred-work scheduler driven entirely by an injectable
/// <see cref="IGameClock"/> and a <see cref="RoundEpochSource"/>. There is no
/// timer, thread, sleep or wall-clock read: the host calls <see cref="RunDue"/>
/// from its game loop, and only work whose due tick is at or before the current
/// tick runs.
/// </summary>
/// <remarks>
/// <para>Ordering: work runs in ascending (due tick, scheduling sequence) order,
/// which is deterministic for a given sequence of Schedule and clock calls.</para>
/// <para>Validity: before a due callback is invoked, the scheduler checks that the
/// handle is still pending, that its generation is still active, that its round
/// epoch is still current (unless the work was scheduled with
/// <see cref="DeferredScope.Global"/>), and that its token is still accepted by
/// the configured <see cref="TokenValidator"/>. Stale work is cancelled, never
/// executed, and recorded in <see cref="DeferredCloseReason"/> and the run
/// result.</para>
/// <para>Ownership: generation-scoped work registers a lease in the generation's
/// ledger, so unloading the generation cancels the work even if the plugin never
/// touches its handle. Round end is detected lazily through the epoch: call
/// <see cref="EndRound"/> or advance <see cref="Epochs"/>; the next
/// <see cref="RunDue"/> rejects work captured for the finished round. Only work
/// explicitly scheduled with <see cref="DeferredScope.Global"/> may survive a
/// round change.</para>
/// <para>Threading: handles and results may be inspected from any thread; public
/// operations take a private lock only for bookkeeping. Callbacks run on the
/// thread that calls <see cref="RunDue"/>, outside that lock, so a callback may
/// schedule or cancel work. A callback that throws is isolated and reported in
/// <see cref="DeferredRunResult.Faults"/>; remaining due work still runs. A
/// nested <see cref="RunDue"/> from inside a callback is a no-op.</para>
/// </remarks>
public sealed class DeferredScheduler : IDisposable
{
    private readonly object _gate = new();
    private readonly IGameClock _clock;
    private readonly RoundEpochSource _epochs;
    private readonly PriorityQueue<Entry, (long DueTick, long Sequence)> _queue = new();
    private readonly HashSet<DeferredHandle> _open = new();
    private IDeferredTokenValidator? _tokenValidator;
    private long _nextId;
    private long _nextSequence;
    private bool _disposed;
    private bool _running;

    /// <summary>
    /// Creates a scheduler over <paramref name="clock"/> (a private
    /// <see cref="GameClock"/> starting at tick 0 by default) and
    /// <paramref name="epochs"/> (a private <see cref="RoundEpochSource"/> by
    /// default). Pass the host's own clock/epoch source to share them.
    /// </summary>
    public DeferredScheduler(IGameClock? clock = null, RoundEpochSource? epochs = null)
    {
        _clock = clock ?? new GameClock();
        _epochs = epochs ?? new RoundEpochSource();
    }

    /// <summary>Clock that defines "now". Never read from the wall clock.</summary>
    public IGameClock Clock => _clock;

    /// <summary>Round epoch source used to validate round-scoped work.</summary>
    public RoundEpochSource Epochs => _epochs;

    /// <summary>
    /// Optional token liveness check, asked only for non-empty tokens at due time.
    /// Runs on the <see cref="RunDue"/> thread; must not block.
    /// </summary>
    public IDeferredTokenValidator? TokenValidator
    {
        get => Volatile.Read(ref _tokenValidator);
        set => Volatile.Write(ref _tokenValidator, value);
    }

    /// <summary>Number of handles still pending (including not-yet-due and doomed entries).</summary>
    public int PendingCount
    {
        get
        {
            lock (_gate)
            {
                return _open.Count;
            }
        }
    }

    /// <summary>Due tick of the next queued entry, or -1 when nothing is queued.</summary>
    public long NextDueTick
    {
        get
        {
            lock (_gate)
            {
                return NextDueLocked();
            }
        }
    }

    /// <summary>True once <see cref="Dispose"/> has run.</summary>
    public bool IsDisposed
    {
        get
        {
            lock (_gate)
            {
                return _disposed;
            }
        }
    }

    /// <summary>
    /// Schedules <paramref name="callback"/> to run when the clock reaches
    /// <c>now + delayTicks</c>, bound to <paramref name="generation"/> and the
    /// current round epoch. The default scope is
    /// <see cref="DeferredScope.Generation"/>. Throws
    /// <see cref="GenerationNotActiveException"/> when the generation is not
    /// Enabled (a dead generation cannot schedule work).
    /// </summary>
    public DeferredHandle Schedule(
        PluginGeneration generation,
        long delayTicks,
        Action callback,
        DeferredToken token = default,
        DeferredScope scope = DeferredScope.Generation,
        string? label = null)
    {
        ArgumentNullException.ThrowIfNull(generation);
        if (delayTicks < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(delayTicks), delayTicks, "A delay cannot be negative.");
        }

        var due = checked(_clock.Tick + delayTicks);
        return ScheduleCore(generation, due, 0, callback, token, scope, label);
    }

    /// <summary>Schedules work for an absolute due tick, bound to a generation.</summary>
    public DeferredHandle ScheduleAt(
        PluginGeneration generation,
        long dueTick,
        Action callback,
        DeferredToken token = default,
        DeferredScope scope = DeferredScope.Generation,
        string? label = null)
    {
        ArgumentNullException.ThrowIfNull(generation);
        if (dueTick < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(dueTick), dueTick, "A due tick cannot be negative.");
        }

        return ScheduleCore(generation, dueTick, 0, callback, token, scope, label);
    }

    /// <summary>
    /// Schedules repeating work: the callback runs at <c>now + initialDelayTicks</c>
    /// and then every <paramref name="intervalTicks"/> ticks while the handle stays
    /// pending and its generation, epoch and token remain valid. Cancelling or
    /// unloading stops future invocations; an invocation already in progress still
    /// completes. The interval must be positive.
    /// </summary>
    public DeferredHandle ScheduleRepeating(
        PluginGeneration generation,
        long intervalTicks,
        Action callback,
        long initialDelayTicks = 0,
        DeferredToken token = default,
        DeferredScope scope = DeferredScope.Generation,
        string? label = null)
    {
        ArgumentNullException.ThrowIfNull(generation);
        if (intervalTicks <= 0)
        {
            throw new ArgumentOutOfRangeException(nameof(intervalTicks), intervalTicks, "A repeat interval must be positive.");
        }

        if (initialDelayTicks < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(initialDelayTicks), initialDelayTicks, "An initial delay cannot be negative.");
        }

        var due = checked(_clock.Tick + initialDelayTicks);
        return ScheduleCore(generation, due, intervalTicks, callback, token, scope, label);
    }

    /// <summary>
    /// Schedules global work with no owning generation: it is not tied to a
    /// generation lease and is never invalidated by a round change. It runs until
    /// it is cancelled, its token is rejected, or the scheduler is disposed.
    /// Use only for work that really must outlive generations/rounds.
    /// </summary>
    public DeferredHandle ScheduleGlobal(
        long delayTicks,
        Action callback,
        DeferredToken token = default,
        string? label = null)
    {
        if (delayTicks < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(delayTicks), delayTicks, "A delay cannot be negative.");
        }

        var due = checked(_clock.Tick + delayTicks);
        return ScheduleCore(null, due, 0, callback, token, DeferredScope.Global, label);
    }

    /// <summary>Schedules global work for an absolute due tick, with no owning generation.</summary>
    public DeferredHandle ScheduleGlobalAt(
        long dueTick,
        Action callback,
        DeferredToken token = default,
        string? label = null)
    {
        if (dueTick < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(dueTick), dueTick, "A due tick cannot be negative.");
        }

        return ScheduleCore(null, dueTick, 0, callback, token, DeferredScope.Global, label);
    }

    /// <summary>
    /// Runs every callback due at or before the current clock tick, in
    /// (due tick, sequence) order. A callback that schedules or cancels work does
    /// not disturb the current pass beyond what the queue already holds. Returns a
    /// report of executed and rejected work. Callback exceptions are isolated and
    /// reported in <see cref="DeferredRunResult.Faults"/>; a token validator that
    /// throws is likewise treated as a token rejection, closes its handle, releases
    /// its lease, and adds a fault. A call made while another pass is running
    /// (including a nested call from inside a callback, or a call from a second
    /// thread) returns <see cref="DeferredRunResult.Empty"/> without blocking.
    /// Handles closed by work that ran earlier in the same pass are reported in the
    /// bucket matching their close reason (Cancelled, or StaleGeneration for an
    /// unloaded generation); they are never executed.
    /// </summary>
    public DeferredRunResult RunDue()
    {
        var executed = 0;
        var cancelled = 0;
        var staleGeneration = 0;
        var staleEpoch = 0;
        var invalidToken = 0;
        List<DeferredFault>? faults = null;

        lock (_gate)
        {
            if (_disposed || _running)
            {
                return DeferredRunResult.Empty;
            }

            _running = true;
        }

        try
        {
            while (true)
            {
                Entry? entry;
                lock (_gate)
                {
                    if (_disposed || !_queue.TryPeek(out entry, out var _))
                    {
                        entry = null;
                    }
                    else
                    {
                        if (entry.DueTick > _clock.Tick)
                        {
                            entry = null;
                        }
                        else
                        {
                            _queue.Dequeue();
                            var handle = entry.Handle;
                            if (!handle.IsPending || !_open.Remove(handle))
                            {
                                // Closed after being queued (for example unloaded by a
                                // callback that ran earlier in this pass): its pending
                                // count was adjusted when it closed. Report the rejected
                                // entry in the bucket that matches its close reason.
                                var reason = handle.CloseReason;
                                if (reason == DeferredCloseReason.Cancelled)
                                {
                                    cancelled++;
                                }
                                else if (reason == DeferredCloseReason.GenerationUnloaded)
                                {
                                    staleGeneration++;
                                }

                                entry = null;
                            }
                            else if (entry.Generation is { IsActive: false })
                            {
                                CloseLocked(handle, DeferredCloseReason.StaleGeneration, removeFromOpen: false);
                                staleGeneration++;
                                entry = null;
                            }
                            else if (entry.Scope == DeferredScope.Generation && entry.Epoch != _epochs.Current)
                            {
                                CloseLocked(handle, DeferredCloseReason.StaleEpoch, removeFromOpen: false);
                                staleEpoch++;
                                entry = null;
                            }
                            else
                            {
                                var validator = _tokenValidator;
                                var tokenRejected = false;
                                Exception? validationFailure = null;
                                if (validator is not null && !handle.Token.IsEmpty)
                                {
                                    try
                                    {
                                        tokenRejected = !validator.IsValid(handle.Token);
                                    }
                                    catch (Exception ex)
                                    {
                                        // A throwing validator is treated as a rejection
                                        // and isolated like a throwing callback: the handle
                                        // is still closed below (so it is never orphaned and
                                        // its lease is released) and the exception is
                                        // reported in the run result's Faults.
                                        tokenRejected = true;
                                        validationFailure = ex;
                                    }
                                }

                                if (validationFailure is not null)
                                {
                                    faults ??= new List<DeferredFault>();
                                    faults.Add(new DeferredFault(handle.Id, handle.Label, validationFailure));
                                }

                                if (tokenRejected)
                                {
                                    CloseLocked(handle, DeferredCloseReason.InvalidToken, removeFromOpen: false);
                                    invalidToken++;
                                    entry = null;
                                }
                                else if (entry.PeriodTicks > 0)
                                {
                                    // Repeating work stays pending; re-arm relative to
                                    // the tick observed now so a large clock jump does
                                    // not produce a catch-up burst.
                                    var nextDue = checked(_clock.Tick + entry.PeriodTicks);
                                    entry.DueTick = nextDue;
                                    handle.AdvanceDueTick(nextDue);
                                    _open.Add(handle);
                                    _queue.Enqueue(entry, (nextDue, entry.Sequence));
                                }
                                else
                                {
                                    handle.MarkCompleted();
                                    handle.ReleaseLease();
                                }
                            }
                        }
                    }
                }

                if (entry is null)
                {
                    if (!HasDueWork())
                    {
                        break;
                    }

                    continue;
                }

                try
                {
                    entry.Callback();
                    executed++;
                }
                catch (Exception ex)
                {
                    faults ??= new List<DeferredFault>();
                    faults.Add(new DeferredFault(entry.Handle.Id, entry.Label, ex));
                }
            }
        }
        finally
        {
            lock (_gate)
            {
                _running = false;
            }
        }

        long nextDue;
        lock (_gate)
        {
            nextDue = NextDueLocked();
        }

        return new DeferredRunResult(
            executed,
            cancelled,
            staleGeneration,
            staleEpoch,
            invalidToken,
            nextDue,
            (IReadOnlyList<DeferredFault>?)faults ?? Array.Empty<DeferredFault>());
    }

    /// <summary>Cancels one handle. Returns true only when this call cancelled it.</summary>
    public bool Cancel(DeferredHandle handle)
    {
        ArgumentNullException.ThrowIfNull(handle);
        lock (_gate)
        {
            if (!ReferenceEquals(handle.Scheduler, this))
            {
                return false;
            }

            return CloseLocked(handle, DeferredCloseReason.Cancelled, removeFromOpen: true);
        }
    }

    /// <summary>
    /// Cancels pending work whose token carries every part of
    /// <paramref name="filter"/> (see <see cref="DeferredToken.Matches"/>). An
    /// empty filter matches nothing. Returns the number of handles cancelled.
    /// </summary>
    public int CancelByToken(DeferredToken filter)
    {
        if (filter.IsEmpty)
        {
            return 0;
        }

        List<DeferredHandle>? doomed = null;
        lock (_gate)
        {
            foreach (var handle in _open)
            {
                if (handle.Token.Matches(filter))
                {
                    (doomed ??= new List<DeferredHandle>()).Add(handle);
                }
            }

            if (doomed is null)
            {
                return 0;
            }

            var cancelled = 0;
            foreach (var handle in doomed)
            {
                if (CloseLocked(handle, DeferredCloseReason.Cancelled, removeFromOpen: true))
                {
                    cancelled++;
                }
            }

            return cancelled;
        }
    }

    /// <summary>Cancels every pending handle still owned by <paramref name="generation"/>.</summary>
    public int CancelGeneration(GenerationId generation)
    {
        List<DeferredHandle>? doomed = null;
        lock (_gate)
        {
            foreach (var handle in _open)
            {
                if (handle.Owner is not null && handle.Owner.Id == generation)
                {
                    (doomed ??= new List<DeferredHandle>()).Add(handle);
                }
            }

            if (doomed is null)
            {
                return 0;
            }

            var cancelled = 0;
            foreach (var handle in doomed)
            {
                if (CloseLocked(handle, DeferredCloseReason.Cancelled, removeFromOpen: true))
                {
                    cancelled++;
                }
            }

            return cancelled;
        }
    }

    /// <summary>Cancels every pending handle. Returns the number cancelled.</summary>
    public int CancelAll()
    {
        lock (_gate)
        {
            var cancelled = 0;
            foreach (var handle in new List<DeferredHandle>(_open))
            {
                if (CloseLocked(handle, DeferredCloseReason.Cancelled, removeFromOpen: true))
                {
                    cancelled++;
                }
            }

            return cancelled;
        }
    }

    /// <summary>
    /// Ends the current round: increments the epoch (keeping the server session),
    /// so round-scoped work captured for the finished round is rejected at the next
    /// <see cref="RunDue"/>. Global work is unaffected. Returns the new epoch.
    /// </summary>
    public RoundEpoch EndRound() => _epochs.EndRound();

    /// <summary>Starts a new server session (and resets the round counter).</summary>
    public RoundEpoch BeginSession(long session) => _epochs.BeginSession(session);

    /// <summary>
    /// Cancels all pending work (reason <see cref="DeferredCloseReason.SchedulerDisposed"/>)
    /// and stops the scheduler. Idempotent. The clock and epoch source are not
    /// disposed (they may be shared with the host).
    /// </summary>
    public void Dispose()
    {
        lock (_gate)
        {
            if (_disposed)
            {
                return;
            }

            _disposed = true;
            foreach (var handle in new List<DeferredHandle>(_open))
            {
                CloseLocked(handle, DeferredCloseReason.SchedulerDisposed, removeFromOpen: true);
            }

            _queue.Clear();
        }
    }

    private DeferredHandle ScheduleCore(
        PluginGeneration? generation,
        long dueTick,
        long periodTicks,
        Action callback,
        DeferredToken token,
        DeferredScope scope,
        string? label)
    {
        ArgumentNullException.ThrowIfNull(callback);
        if (scope == DeferredScope.Generation && generation is null)
        {
            throw new ArgumentNullException(nameof(generation), "Round-scoped work requires an owning generation; use ScheduleGlobal for global work.");
        }

        if (!Enum.IsDefined(scope))
        {
            throw new ArgumentOutOfRangeException(nameof(scope), scope, "Unknown deferred scope.");
        }

        lock (_gate)
        {
            if (_disposed)
            {
                throw new ObjectDisposedException(nameof(DeferredScheduler));
            }
        }

        var epoch = _epochs.Current;
        var creationTick = _clock.Tick;
        var handle = new DeferredHandle(
            this,
            Interlocked.Increment(ref _nextId),
            creationTick,
            dueTick,
            periodTicks,
            generation,
            epoch,
            token,
            scope,
            label);

        // Register the lease before publishing the handle. A generation that died
        // in between rejects the registration (typed GenerationNotActiveException),
        // and a lease revoked concurrently closes the handle, so the check under
        // the lock below never enqueues a dead generation's work.
        if (generation is not null)
        {
            var lease = generation.RegisterLease("deferred", handle.CancelFromGenerationUnload);
            handle.AttachLease(lease);
        }

        lock (_gate)
        {
            if (_disposed)
            {
                handle.ReleaseLease();
                throw new ObjectDisposedException(nameof(DeferredScheduler));
            }

            if (handle.IsPending)
            {
                var sequence = Interlocked.Increment(ref _nextSequence);
                handle.Sequence = sequence;
                _open.Add(handle);
                _queue.Enqueue(
                    new Entry(handle, dueTick, sequence, callback, periodTicks, generation, epoch, scope, label),
                    (dueTick, sequence));
            }
        }

        return handle;
    }

    /// <summary>Generation-unload path: revoke the lease's handle with the unload reason.</summary>
    internal void CloseFromLease(DeferredHandle handle)
    {
        lock (_gate)
        {
            CloseLocked(handle, DeferredCloseReason.GenerationUnloaded, removeFromOpen: true);
        }
    }

    // Must be called with the scheduler lock held. Removes the handle from the
    // open set when the caller has not already done so, records the reason, and
    // releases its generation lease.
    private bool CloseLocked(DeferredHandle handle, DeferredCloseReason reason, bool removeFromOpen)
    {
        if (reason == DeferredCloseReason.Completed)
        {
            throw new ArgumentException("Completed work is closed by the run loop, not by CloseLocked.", nameof(reason));
        }

        var closed = handle.TryClose(reason);
        if (!closed)
        {
            return false;
        }

        if (removeFromOpen)
        {
            _open.Remove(handle);
        }

        handle.ReleaseLease();
        return true;
    }

    // Must be called with the scheduler lock held. Uses the open-handle set so
    // queued tombstones for already-cancelled work are never reported as next due.
    private long NextDueLocked()
    {
        long next = -1;
        foreach (var handle in _open)
        {
            var due = handle.DueTick;
            if (next < 0 || due < next)
            {
                next = due;
            }
        }

        return next;
    }

    private bool HasDueWork()
    {
        lock (_gate)
        {
            if (_disposed || !_queue.TryPeek(out var entry, out _))
            {
                return false;
            }

            return entry.DueTick <= _clock.Tick;
        }
    }

    private sealed class Entry
    {
        public Entry(
            DeferredHandle handle,
            long dueTick,
            long sequence,
            Action callback,
            long periodTicks,
            PluginGeneration? generation,
            RoundEpoch epoch,
            DeferredScope scope,
            string? label)
        {
            Handle = handle;
            DueTick = dueTick;
            Sequence = sequence;
            Callback = callback;
            PeriodTicks = periodTicks;
            Generation = generation;
            Epoch = epoch;
            Scope = scope;
            Label = label;
        }

        public DeferredHandle Handle { get; }

        public long DueTick { get; set; }

        public long Sequence { get; }

        public Action Callback { get; }

        public long PeriodTicks { get; }

        public PluginGeneration? Generation { get; }

        public RoundEpoch Epoch { get; }

        public DeferredScope Scope { get; }

        public string? Label { get; }
    }
}
