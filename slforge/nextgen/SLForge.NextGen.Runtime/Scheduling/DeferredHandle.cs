using System;
using System.Threading;
using SLForge.NextGen.Runtime.Lifecycle;

namespace SLForge.NextGen.Runtime.Scheduling;

/// <summary>
/// Handle for one scheduled callback. Cancelling or disposing the handle prevents
/// the callback from running; the same happens automatically when the owning
/// generation unloads (the scheduler registers a lease for that). The handle is
/// safe to inspect and cancel from any thread, and cancel is idempotent.
/// </summary>
public sealed class DeferredHandle : IDisposable
{
    private readonly DeferredScheduler _scheduler;
    private readonly long _creationTick;
    private readonly long _periodTicks;
    private int _state; // 0 pending, 1 completed, 2 cancelled
    private int _closeReason = -1;
    private long _dueTick;
    private long _sequence;
    private GenerationLease? _lease;

    internal DeferredHandle(
        DeferredScheduler scheduler,
        long id,
        long creationTick,
        long dueTick,
        long periodTicks,
        PluginGeneration? owner,
        RoundEpoch epoch,
        DeferredToken token,
        DeferredScope scope,
        string? label)
    {
        _scheduler = scheduler;
        _creationTick = creationTick;
        _dueTick = dueTick;
        _periodTicks = periodTicks;
        Owner = owner;
        Epoch = epoch;
        Token = token;
        Scope = scope;
        Label = label;
        Id = id;
    }

    /// <summary>Process-unique id assigned in scheduling order.</summary>
    public long Id { get; }

    /// <summary>Generation that owns the work, or null for a global-only entry.</summary>
    public PluginGeneration? Owner { get; }

    /// <summary>Generation that owns the work, if any.</summary>
    public GenerationId? Generation => Owner?.Id;

    /// <summary>Round epoch captured when the work was scheduled.</summary>
    public RoundEpoch Epoch { get; }

    /// <summary>Ownership token captured when the work was scheduled.</summary>
    public DeferredToken Token { get; }

    public DeferredScope Scope { get; }

    /// <summary>Optional diagnostic label.</summary>
    public string? Label { get; }

    /// <summary>Tick at which the work was scheduled.</summary>
    public long CreationTick => _creationTick;

    /// <summary>Tick at which the work is next due.</summary>
    public long DueTick => Volatile.Read(ref _dueTick);

    /// <summary>Repeat interval in ticks, or 0 for one-shot work.</summary>
    public long PeriodTicks => _periodTicks;

    /// <summary>True until the work runs (one-shot), is cancelled, or is invalidated.</summary>
    public bool IsPending => Volatile.Read(ref _state) == 0;

    /// <summary>True when a one-shot callback ran.</summary>
    public bool IsCompleted => Volatile.Read(ref _state) == 1;

    /// <summary>True when the work was cancelled or invalidated.</summary>
    public bool IsCancelled => Volatile.Read(ref _state) == 2;

    /// <summary>Why the work stopped being pending; null while pending.</summary>
    public DeferredCloseReason? CloseReason
    {
        get
        {
            var reason = Volatile.Read(ref _closeReason);
            return reason < 0 ? null : (DeferredCloseReason)reason;
        }
    }

    /// <summary>Cancels the work. Idempotent; returns true only when this call cancelled it.</summary>
    public bool Cancel() => _scheduler.Cancel(this);

    /// <summary>Same as <see cref="Cancel"/>; makes the handle usable in a using block.</summary>
    public void Dispose() => Cancel();

    internal DeferredScheduler Scheduler => _scheduler;

    internal long Sequence
    {
        get => Volatile.Read(ref _sequence);
        set => Volatile.Write(ref _sequence, value);
    }

    /// <summary>Called once on the generation-unload path (the lease's revoke action).</summary>
    internal void CancelFromGenerationUnload() => _scheduler.CloseFromLease(this);

    internal void AdvanceDueTick(long dueTick) => Volatile.Write(ref _dueTick, dueTick);

    internal void AttachLease(GenerationLease lease) => Interlocked.Exchange(ref _lease, lease);

    internal bool TryClose(DeferredCloseReason reason)
    {
        var state = Volatile.Read(ref _closeReason) >= 0 ? 1 : 0;
        if (state != 0)
        {
            return false;
        }

        if (Interlocked.CompareExchange(ref _state, 2, 0) != 0)
        {
            return false;
        }

        Volatile.Write(ref _closeReason, (int)reason);
        return true;
    }

    internal void MarkCompleted()
    {
        if (Interlocked.CompareExchange(ref _state, 1, 0) == 0)
        {
            Volatile.Write(ref _closeReason, (int)DeferredCloseReason.Completed);
        }
    }

    internal void ReleaseLease()
    {
        var lease = Interlocked.Exchange(ref _lease, null);
        lease?.Dispose();
    }

    public override string ToString()
    {
        var status = IsPending ? "pending" : IsCompleted ? "completed" : "cancelled";
        return $"deferred#{Id} due={DueTick} {status} scope={Scope} owner={Owner?.Id.ToString() ?? "none"}" +
               (Label is null ? string.Empty : $" label='{Label}'");
    }
}
