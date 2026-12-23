using System;
using System.Collections.Generic;
using System.Globalization;
using System.Threading;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Revisions;
using SLForge.NextGen.Runtime.Results;
using SLForge.NextGen.Runtime.Threading;

namespace SLForge.NextGen.Runtime.Events;

/// <summary>
/// The complete damage vertical slice: one game action is admitted on the owner
/// thread, dispatched as a synchronous <see cref="EventKind.BeforeDamage"/> to
/// plugins (which may mutate the proposal or veto it), validated, committed once
/// against an <see cref="IDamageWorld"/> with a revision precondition, and, only
/// on success, announced as an immutable <see cref="EventKind.AfterDamage"/>.
/// </summary>
/// <remarks>
/// <para><b>Phase order.</b> Admission (owner thread + a consistency read of the
/// victim) → pre-handlers in a deterministic total order → validation of the final
/// amount/type and entity preconditions → a single compare-and-apply commit →
/// post-handlers. A veto or a failed validation performs no world write and raises
/// no post event. A successful commit raises the post event exactly once.</para>
/// <para><b>Revisions and round pinning.</b> The pipeline commits against a
/// concrete revision and round epoch: the caller's
/// <see cref="DamageRequest.ExpectedRevision"/> / <see cref="DamageRequest.ExpectedRoundEpoch"/>
/// when supplied, otherwise the values observed at admission. Validation re-reads
/// the victim and must still see those pinned values, and the world repeats the
/// authoritative check atomically in <see cref="IDamageWorld.TryApplyDamage"/>.
/// A mismatch is a typed <see cref="OperationStatus.RevisionMismatch"/> or a
/// stale/expired failure; it never advances a revision.</para>
/// <para><b>Idempotency.</b> One <see cref="ApplyDamage"/> call is one action:
/// it commits at most once. Cross-call command deduplication by an external
/// command id is the command processor's responsibility, not this pipeline's.</para>
/// <para><b>Reentrancy.</b> A handler that calls <see cref="ApplyDamage"/> again
/// enters a nested dispatch on the same bus. The bus counts nested pre and post
/// dispatches and refuses to invoke handlers past
/// <see cref="EventBus.MaxDispatchDepth"/> (32). A pre dispatch that was refused
/// produces a typed failure with <see cref="OperationStatus.CallbackDepthExceeded"/>
/// and <see cref="ErrorCode.CallbackDepthExceeded"/> and
/// no commit; a post dispatch that was refused after a successful commit leaves
/// the commit in place and is reported through
/// <see cref="DamageOutcome.PostDispatchTruncated"/>.</para>
/// <para><b>Threading.</b> Pass the same <see cref="OwnerThreadGuard"/> here and to
/// the <see cref="EventBus"/>. The pipeline checks it before reading the world so
/// an off-owner call returns <see cref="OperationStatus.Rejected"/> with
/// <see cref="ErrorCode.OwnerThreadViolation"/> without touching the bus.</para>
/// <para><b>Trusted in-process boundary.</b> Plugins run in the same CoreCLR
/// process with the same privileges as the runtime. Per-handler staged rollback,
/// exception isolation and read-only post payloads protect game state and
/// cooperative plugins from mistakes; they are not a security sandbox. A hostile
/// plugin can still call arbitrary .NET APIs, block the owner thread or bypass
/// these mechanisms. Untrusted plugins require out-of-process isolation.</para>
/// </remarks>
public sealed class DamagePipeline
{
    private readonly EventBus _bus;
    private readonly IDamageWorld _world;
    private readonly DamageValidator _validator;
    private readonly OwnerThreadGuard? _ownerThread;
    private long _damageCounter;

    /// <summary>Creates a pipeline over a bus and a world.</summary>
    /// <param name="bus">Event bus; pass the same owner-thread guard used here.</param>
    /// <param name="world">Authoritative state the damage is committed against.</param>
    /// <param name="validator">Pre-commit validator; defaults to a new <see cref="DamageValidator"/>.</param>
    /// <param name="ownerThread">Optional owner-thread guard; when supplied, admission rejects foreign threads.</param>
    public DamagePipeline(
        EventBus bus,
        IDamageWorld world,
        DamageValidator? validator = null,
        OwnerThreadGuard? ownerThread = null)
    {
        ArgumentNullException.ThrowIfNull(bus);
        ArgumentNullException.ThrowIfNull(world);
        _bus = bus;
        _world = world;
        _validator = validator ?? new DamageValidator();
        _ownerThread = ownerThread;
    }

    /// <summary>The event bus this pipeline dispatches through.</summary>
    public EventBus Bus => _bus;

    /// <summary>The world this pipeline commits against.</summary>
    public IDamageWorld World => _world;

    /// <summary>The validator used before commit.</summary>
    public DamageValidator Validator => _validator;

    /// <summary>
    /// Runs one damage action through admission, pre-handlers, validation, commit
    /// and (on success) post-handlers. Never throws for an expected condition; see
    /// the class remarks for the phase order and limits.
    /// </summary>
    /// <param name="request">The game-action request. It is never mutated.</param>
    /// <returns>
    /// A typed outcome. The payload <see cref="OperationOutcome{T}.Value"/> is
    /// present for every terminal status, including cancelled and rejected actions,
    /// so callers can inspect the cancellation reason, handler trace and any isolated
    /// faults. <see cref="OperationOutcome{T}.IsSuccess"/> is true only when the
    /// world applied the damage exactly once.
    /// </returns>
    public OperationOutcome<DamageOutcome> ApplyDamage(DamageRequest request)
    {
        ArgumentNullException.ThrowIfNull(request);

        var state = new OutcomeState
        {
            Request = request,
            DamageId = string.IsNullOrWhiteSpace(request.DamageId)
                ? "dmg-" + Interlocked.Increment(ref _damageCounter).ToString("D8", CultureInfo.InvariantCulture)
                : request.DamageId!,
            DamageType = request.DamageType ?? string.Empty,
            ExpectedRevision = request.ExpectedRevision ?? Revision.Initial,
        };

        // 1. Admission: owner thread.
        if (_ownerThread is not null)
        {
            OwnerThreadAdmission admission = _ownerThread.TryAdmit();
            if (admission.IsRejected)
            {
                var error = OperationError.Create(
                    ErrorCode.OwnerThreadViolation,
                    $"ApplyDamage for '{state.DamageId}' was called on thread {admission.ActualThreadId}, " +
                    $"but the owner thread is {admission.ExpectedThreadId}.",
                    new Dictionary<string, string>(StringComparer.Ordinal)
                    {
                        ["expectedThreadId"] = admission.ExpectedThreadId.ToString(CultureInfo.InvariantCulture),
                        ["actualThreadId"] = admission.ActualThreadId.ToString(CultureInfo.InvariantCulture),
                    });
                return Reject(state, OperationStatus.Rejected, error);
            }
        }

        // 2. Admission read: consistency pre-check before any handler can observe the action.
        DamageSnapshot? admitted = _world.Read(request.Victim);
        if (admitted is null)
        {
            state.ExpectedRevision = request.ExpectedRevision ?? Revision.Initial;
            return Reject(
                state,
                OperationStatus.NotFound,
                OperationError.Create(
                    ErrorCode.EntityNotFound,
                    $"Victim {request.Victim.Value} does not exist.",
                    "victim", request.Victim.Value.ToString(CultureInfo.InvariantCulture)));
        }

        state.Revision = admitted.Revision;
        state.ExpectedRevision = request.ExpectedRevision ?? admitted.Revision;
        state.RoundEpoch = admitted.RoundEpoch;
        // Pin the round: an action admitted in one round must not commit after the
        // world advanced to another round, even when the caller supplied no explicit
        // ExpectedRoundEpoch. The explicit value wins when present.
        state.ExpectedRoundEpoch = request.ExpectedRoundEpoch ?? admitted.RoundEpoch;

        if (admitted.Generation != request.VictimGeneration)
        {
            return Reject(
                state,
                OperationStatus.Stale,
                OperationError.Create(
                    ErrorCode.StaleEntity,
                    $"Victim {request.Victim.Value} is at generation {admitted.Generation}, but the action was " +
                    $"produced for generation {request.VictimGeneration}.",
                    new Dictionary<string, string>(StringComparer.Ordinal)
                    {
                        ["expectedGeneration"] = request.VictimGeneration.ToString(CultureInfo.InvariantCulture),
                        ["actualGeneration"] = admitted.Generation.ToString(CultureInfo.InvariantCulture),
                    }));
        }

        if (!admitted.IsAlive)
        {
            return Reject(
                state,
                OperationStatus.Rejected,
                OperationError.Create(
                    ErrorCode.Rejected,
                    $"Victim {request.Victim.Value} at generation {admitted.Generation} is not alive.",
                    new Dictionary<string, string>(StringComparer.Ordinal)
                    {
                        ["offendingInvariant"] = nameof(DamageInvariantFailure.VictimDead),
                    }));
        }

        if (request.ExpectedRoundEpoch.HasValue && admitted.RoundEpoch != request.ExpectedRoundEpoch.Value)
        {
            return Reject(
                state,
                OperationStatus.Stale,
                OperationError.Create(
                    ErrorCode.Expired,
                    $"Victim {request.Victim.Value} is in round epoch {admitted.RoundEpoch}, but the action targets " +
                    $"round epoch {request.ExpectedRoundEpoch.Value}.",
                    new Dictionary<string, string>(StringComparer.Ordinal)
                    {
                        ["expectedRoundEpoch"] = request.ExpectedRoundEpoch.Value.ToString(CultureInfo.InvariantCulture),
                        ["actualRoundEpoch"] = admitted.RoundEpoch.ToString(CultureInfo.InvariantCulture),
                    }));
        }

        if (request.ExpectedRevision is Revision explicitRevision && admitted.Revision != explicitRevision)
        {
            return Reject(
                state,
                OperationStatus.RevisionMismatch,
                OperationError.RevisionMismatch(
                    explicitRevision,
                    admitted.Revision,
                    $"Victim {request.Victim.Value} is at revision {admitted.Revision.Value}, but revision " +
                    $"{explicitRevision.Value} was expected."));
        }

        // 3. BeforeDamage: a detached working copy, synchronous, deterministic order.
        var args = new BeforeDamageArgs(
            state.DamageId,
            request.Victim,
            request.Attacker,
            request.Amount,
            request.DamageType ?? string.Empty);

        BeforeDamageDispatch before;
        try
        {
            before = _bus.BeforeDamage.Dispatch(args);
        }
        catch (OwnerThreadViolationException exception)
        {
            // The bus guard disagreed with the pipeline guard (for example only the bus
            // was configured with one). No handler ran because the bus asserts first.
            return Reject(
                state,
                OperationStatus.Rejected,
                OperationError.Create(ErrorCode.OwnerThreadViolation, exception.Message));
        }

        state.Before = before.Invocations;
        state.Faults = before.Faults;
        state.DamageType = args.DamageType ?? string.Empty;

        if (before.DepthExceeded)
        {
            return Reject(
                state,
                OperationStatus.CallbackDepthExceeded,
                OperationError.Create(
                    ErrorCode.CallbackDepthExceeded,
                    $"BeforeDamage dispatch for '{state.DamageId}' exceeded the per-bus reentrancy limit of " +
                    $"{EventBus.MaxDispatchDepth}; no handler ran and nothing was committed.",
                    new Dictionary<string, string>(StringComparer.Ordinal)
                    {
                        ["maxDispatchDepth"] = EventBus.MaxDispatchDepth.ToString(CultureInfo.InvariantCulture),
                        ["dispatchDepth"] = _bus.DispatchDepth.ToString(CultureInfo.InvariantCulture),
                    }));
        }

        if (args.IsCancelled)
        {
            state.WasCancelled = true;
            state.CancelReason = args.CancelReason;
            var details = new Dictionary<string, string>(StringComparer.Ordinal)
            {
                ["cancelReason"] = args.CancelReason ?? string.Empty,
            };
            return Reject(
                state,
                OperationStatus.Cancelled,
                OperationError.Create(
                    ErrorCode.Cancelled,
                    $"Damage action '{state.DamageId}' on victim {request.Victim.Value} was cancelled before commit.",
                    details));
        }

        // 4. Validate the final proposal against a fresh read. The world repeats these
        // checks atomically at commit; this gate yields a precise typed rejection.
        DamageSnapshot? current = _world.Read(request.Victim);
        state.Revision = current?.Revision ?? state.Revision;
        state.RoundEpoch = current?.RoundEpoch ?? state.RoundEpoch;

        DamageValidationResult validation = _validator.Validate(
            request,
            args.Amount,
            args.DamageType ?? string.Empty,
            current,
            state.ExpectedRevision,
            state.ExpectedRoundEpoch);
        if (!validation.IsValid)
        {
            return Reject(
                state,
                StatusFor(validation.Failure),
                ErrorFor(validation.Failure, request, state, validation.Message, current));
        }

        // 5. Commit exactly once. The world is the single authority for the compare-and-apply.
        var commitRequest = new DamageCommitRequest
        {
            DamageId = state.DamageId,
            Attacker = request.Attacker,
            Victim = request.Victim,
            VictimGeneration = request.VictimGeneration,
            ExpectedRevision = state.ExpectedRevision,
            ExpectedRoundEpoch = state.ExpectedRoundEpoch,
            Amount = args.Amount,
            DamageType = args.DamageType ?? string.Empty,
        };

        OperationResult<DamageCommit> commitResult;
        try
        {
            commitResult = _world.TryApplyDamage(commitRequest);
        }
        catch (OwnerThreadViolationException exception)
        {
            return Reject(
                state,
                OperationStatus.Rejected,
                OperationError.Create(ErrorCode.OwnerThreadViolation, exception.Message));
        }

        if (!commitResult.IsSuccess || commitResult.Value is null)
        {
            // No commit happened, so no post event is raised and the revision is not advanced.
            OperationError error = commitResult.Error ?? OperationError.FromStatus(commitResult.Status);
            state.Committed = false;
            state.Revision = current?.Revision ?? state.Revision;
            return OperationOutcome<DamageOutcome>.Failure(
                commitResult.Status == OperationStatus.Applied ? OperationStatus.Rejected : commitResult.Status,
                error.WithDetail("damageId", state.DamageId),
                state.Freeze());
        }

        DamageCommit commit = commitResult.Value;
        state.Committed = true;
        state.Killed = commit.Killed;
        state.AppliedAmount = commit.AppliedAmount;
        state.Revision = commit.Revision;

        // 6. AfterDamage: exactly once, after the commit, from an immutable post snapshot.
        var afterArgs = new AfterDamageArgs(
            state.DamageId,
            request.Victim,
            request.Attacker,
            args.OriginalAmount,
            commit.AppliedAmount,
            args.DamageType ?? string.Empty,
            commit.Revision.Value,
            commit.Killed);

        AfterDamageDispatch after;
        try
        {
            after = _bus.AfterDamage.Dispatch(afterArgs);
        }
        catch (OwnerThreadViolationException)
        {
            // The commit is already applied and cannot be rolled back by a post phase.
            state.PostDispatchTruncated = true;
            return OperationOutcome<DamageOutcome>.Success(state.Freeze());
        }

        state.After = after.Invocations;
        state.Faults = Combine(first: before.Faults, second: after.Faults);
        state.PostDispatchTruncated = after.DepthExceeded;

        return OperationOutcome<DamageOutcome>.Success(state.Freeze());
    }

    private static OperationOutcome<DamageOutcome> Reject(
        OutcomeState state,
        OperationStatus status,
        OperationError error)
    {
        return OperationOutcome<DamageOutcome>.Failure(
            status,
            error.WithDetail("damageId", state.DamageId),
            state.Freeze());
    }

    private static OperationStatus StatusFor(DamageInvariantFailure failure) =>
        failure switch
        {
            DamageInvariantFailure.EntityNotFound => OperationStatus.NotFound,
            DamageInvariantFailure.StaleEntity => OperationStatus.Stale,
            DamageInvariantFailure.RoundExpired => OperationStatus.Stale,
            DamageInvariantFailure.RevisionMismatch => OperationStatus.RevisionMismatch,
            DamageInvariantFailure.InvalidAmount => OperationStatus.ValidationFailed,
            DamageInvariantFailure.InvalidDamageType => OperationStatus.ValidationFailed,
            // VictimDead observed after admission (for example a pre-handler killed the victim).
            _ => OperationStatus.Rejected
        };

    private static OperationError ErrorFor(
        DamageInvariantFailure failure,
        DamageRequest request,
        OutcomeState state,
        string? message,
        DamageSnapshot? current)
    {
        var text = message ?? $"Damage validation failed: {failure}.";
        switch (failure)
        {
            case DamageInvariantFailure.RevisionMismatch:
                return OperationError.RevisionMismatch(
                    state.ExpectedRevision,
                    current?.Revision ?? state.Revision,
                    text);
            case DamageInvariantFailure.EntityNotFound:
                return OperationError.Create(
                    ErrorCode.EntityNotFound,
                    text,
                    "victim", request.Victim.Value.ToString(CultureInfo.InvariantCulture));
            case DamageInvariantFailure.StaleEntity:
                return OperationError.Create(
                    ErrorCode.StaleEntity,
                    text,
                    new Dictionary<string, string>(StringComparer.Ordinal)
                    {
                        ["expectedGeneration"] = request.VictimGeneration.ToString(CultureInfo.InvariantCulture),
                        ["actualGeneration"] = (current?.Generation ?? 0).ToString(CultureInfo.InvariantCulture),
                    });
            case DamageInvariantFailure.RoundExpired:
                return OperationError.Create(
                    ErrorCode.Expired,
                    text,
                    new Dictionary<string, string>(StringComparer.Ordinal)
                    {
                        ["expectedRoundEpoch"] = (state.ExpectedRoundEpoch ?? 0).ToString(CultureInfo.InvariantCulture),
                        ["actualRoundEpoch"] = (current?.RoundEpoch ?? 0).ToString(CultureInfo.InvariantCulture),
                    });
            case DamageInvariantFailure.VictimDead:
                return OperationError.Create(
                    ErrorCode.Rejected,
                    text,
                    "offendingInvariant", nameof(DamageInvariantFailure.VictimDead));
            default:
                return OperationError.Create(
                    ErrorCode.ValidationFailed,
                    text,
                    "offendingInvariant", failure.ToString());
        }
    }

    private static IReadOnlyList<EventFault> Combine(IReadOnlyList<EventFault> first, IReadOnlyList<EventFault> second)
    {
        if (second.Count == 0)
        {
            return first;
        }

        if (first.Count == 0)
        {
            return second;
        }

        var combined = new List<EventFault>(first.Count + second.Count);
        combined.AddRange(first);
        combined.AddRange(second);
        return combined.AsReadOnly();
    }

    /// <summary>Mutable accumulator used to build the immutable outcome on every exit path.</summary>
    private sealed class OutcomeState
    {
        public required DamageRequest Request { get; init; }

        public required string DamageId { get; init; }

        public string DamageType { get; set; } = string.Empty;

        public double AppliedAmount { get; set; }

        public Revision ExpectedRevision { get; set; }

        public Revision Revision { get; set; }

        public long RoundEpoch { get; set; }

        public long? ExpectedRoundEpoch { get; set; }

        public bool Killed { get; set; }

        public bool Committed { get; set; }

        public bool WasCancelled { get; set; }

        public string? CancelReason { get; set; }

        public IReadOnlyList<HandlerInvocation> Before { get; set; } = Array.Empty<HandlerInvocation>();

        public IReadOnlyList<HandlerInvocation> After { get; set; } = Array.Empty<HandlerInvocation>();

        public IReadOnlyList<EventFault> Faults { get; set; } = Array.Empty<EventFault>();

        public bool PostDispatchTruncated { get; set; }

        public DamageOutcome Freeze()
        {
            return new DamageOutcome(
                DamageId,
                Request.Attacker,
                Request.Victim,
                Request.VictimGeneration,
                Request.Amount,
                AppliedAmount,
                DamageType,
                ExpectedRevision,
                Revision,
                RoundEpoch,
                Killed,
                Committed,
                WasCancelled,
                CancelReason,
                new List<HandlerInvocation>(Before).AsReadOnly(),
                new List<HandlerInvocation>(After).AsReadOnly(),
                new List<EventFault>(Faults).AsReadOnly(),
                PostDispatchTruncated);
        }
    }
}
