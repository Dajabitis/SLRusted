using System;
using System.Collections.Generic;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Revisions;
using SLForge.NextGen.Runtime.Results;

namespace SLForge.NextGen.Runtime.Events;

/// <summary>
/// A game-action request to damage one entity. It is the input to
/// <see cref="DamagePipeline.ApplyDamage"/> and is never mutated by the pipeline
/// or by plugins; the pipeline constructs a detached <see cref="BeforeDamageArgs"/>
/// working copy from it.
/// </summary>
public sealed class DamageRequest
{
    /// <summary>
    /// Stable id for this damage action. When null, the pipeline generates one.
    /// It is echoed to events and outcomes for correlation.
    /// </summary>
    public string? DamageId { get; init; }

    /// <summary>Entity that caused the damage. <see cref="EntityId.None"/> means environmental damage.</summary>
    public EntityId Attacker { get; init; }

    /// <summary>Entity receiving the damage.</summary>
    public EntityId Victim { get; init; }

    /// <summary>
    /// Generation of the victim slot at the time the game action was produced.
    /// A mismatch against the world's current generation at validation or commit
    /// time is rejected as stale, so a reused id can never receive the damage.
    /// </summary>
    public long VictimGeneration { get; init; }

    /// <summary>Requested damage amount. Must be finite and non-negative after pre-handlers.</summary>
    public double Amount { get; init; }

    /// <summary>Damage type/cause label (for example "bullet"); defaults to "generic".</summary>
    public string DamageType { get; init; } = "generic";

    /// <summary>
    /// Revision precondition for the victim. When null, the pipeline captures the
    /// victim revision at admission (before pre-handlers run) and requires the world
    /// to still be at that revision at commit (optimistic concurrency). Re-reads
    /// after pre-handlers must match that captured revision.
    /// </summary>
    public Revision? ExpectedRevision { get; init; }

    /// <summary>
    /// Round epoch the action belongs to. When null, the pipeline pins the victim's
    /// epoch at admission; either way validation and the commit request carry the
    /// pinned epoch, so damage produced for an ended round is rejected as stale even
    /// if a pre-handler or concurrent actor advances the world to a new round.
    /// </summary>
    public long? ExpectedRoundEpoch { get; init; }
}

/// <summary>
/// Immutable view of a damageable entity used for validation. The generation is the
/// slot-reuse guard; the revision is the optimistic-concurrency guard.
/// </summary>
public sealed class DamageSnapshot
{
    /// <summary>Creates a snapshot.</summary>
    public DamageSnapshot(
        EntityId id,
        long generation,
        Revision revision,
        double health,
        bool isAlive,
        long roundEpoch = 0)
    {
        Id = id;
        Generation = generation;
        Revision = revision;
        Health = health;
        IsAlive = isAlive;
        RoundEpoch = roundEpoch;
    }

    /// <summary>Entity id.</summary>
    public EntityId Id { get; }

    /// <summary>Current slot generation for the entity id.</summary>
    public long Generation { get; }

    /// <summary>Current state revision.</summary>
    public Revision Revision { get; }

    /// <summary>Current health.</summary>
    public double Health { get; }

    /// <summary>False once the entity has died or been despawned.</summary>
    public bool IsAlive { get; }

    /// <summary>Round epoch the entity currently belongs to.</summary>
    public long RoundEpoch { get; }
}

/// <summary>
/// Commit request handed to the world. All values are detached copies, so later
/// mutation of event arguments cannot change a pending commit.
/// </summary>
public sealed class DamageCommitRequest
{
    /// <summary>Correlation id of the damage action.</summary>
    public required string DamageId { get; init; }

    /// <summary>Attacker (or <see cref="EntityId.None"/>).</summary>
    public EntityId Attacker { get; init; }

    /// <summary>Victim id.</summary>
    public EntityId Victim { get; init; }

    /// <summary>Generation the commit is allowed to apply to.</summary>
    public long VictimGeneration { get; init; }

    /// <summary>
    /// Revision the world must still observe when it applies. The pipeline always
    /// supplies a concrete revision: the caller's precondition when given, otherwise
    /// the revision read during validation.
    /// </summary>
    public required Revision ExpectedRevision { get; init; }

    /// <summary>Round epoch the commit is allowed to apply to, when provided.</summary>
    public long? ExpectedRoundEpoch { get; init; }

    /// <summary>Final damage amount after pre-handlers.</summary>
    public double Amount { get; init; }

    /// <summary>Final damage type after pre-handlers.</summary>
    public string DamageType { get; init; } = "generic";
}

/// <summary>
/// Result of a successful world commit. The world must have applied the damage
/// exactly once and advanced the victim's revision.
/// </summary>
public sealed class DamageCommit
{
    /// <summary>Creates a commit result.</summary>
    public DamageCommit(Revision revision, bool killed, double appliedAmount)
    {
        Revision = revision;
        Killed = killed;
        AppliedAmount = appliedAmount;
    }

    /// <summary>Victim revision after the damage was applied.</summary>
    public Revision Revision { get; }

    /// <summary>True when this damage killed the victim.</summary>
    public bool Killed { get; }

    /// <summary>Amount actually applied by the world (may be clamped by world rules, e.g. to remaining health).</summary>
    public double AppliedAmount { get; }
}

/// <summary>
/// The world abstraction the damage pipeline commits against. A production
/// implementation projects the real game state; tests can use an in-memory fake.
/// </summary>
/// <remarks>
/// <para><b>Atomicity.</b> <see cref="TryApplyDamage"/> must compare-and-apply: it
/// applies at most once, only if the victim still has the requested generation and
/// revision (and round epoch when supplied), and only if the victim is alive. On any
/// mismatch it must leave state untouched and return the corresponding failure.</para>
/// <para><b>Threading.</b> Both methods are called on the owner thread. The world
/// is the single authority for atomic validation, so the pipeline's pre-checks are
/// advisory and the world's commit-time checks are authoritative.</para>
/// </remarks>
public interface IDamageWorld
{
    /// <summary>
    /// Reads the current entity state, or null when no entity occupies the id.
    /// This is a validation read, not a reservation; the commit re-checks.
    /// </summary>
    DamageSnapshot? Read(EntityId id);

    /// <summary>
    /// Atomically applies a damage commit and returns its typed result. The result
    /// must be successful only when the damage was applied exactly once.
    /// </summary>
    OperationResult<DamageCommit> TryApplyDamage(DamageCommitRequest request);
}

/// <summary>
/// Immutable outcome of one damage action, returned for every terminal status
/// (applied, cancelled, stale, revision mismatch, validation failure, world rejection).
/// </summary>
public sealed class DamageOutcome
{
    internal DamageOutcome(
        string damageId,
        EntityId attacker,
        EntityId victim,
        long victimGeneration,
        double originalAmount,
        double appliedAmount,
        string damageType,
        Revision expectedRevision,
        Revision revision,
        long roundEpoch,
        bool killed,
        bool committed,
        bool wasCancelled,
        string? cancelReason,
        IReadOnlyList<HandlerInvocation> beforeHandlers,
        IReadOnlyList<HandlerInvocation> afterHandlers,
        IReadOnlyList<EventFault> faults,
        bool postDispatchTruncated = false)
    {
        DamageId = damageId;
        Attacker = attacker;
        Victim = victim;
        VictimGeneration = victimGeneration;
        OriginalAmount = originalAmount;
        AppliedAmount = appliedAmount;
        DamageType = damageType;
        ExpectedRevision = expectedRevision;
        Revision = revision;
        RoundEpoch = roundEpoch;
        Killed = killed;
        Committed = committed;
        WasCancelled = wasCancelled;
        CancelReason = cancelReason;
        BeforeHandlers = beforeHandlers;
        AfterHandlers = afterHandlers;
        Faults = faults;
        PostDispatchTruncated = postDispatchTruncated;
    }

    /// <summary>Correlation id of the damage action.</summary>
    public string DamageId { get; }

    /// <summary>Attacker (or <see cref="EntityId.None"/>).</summary>
    public EntityId Attacker { get; }

    /// <summary>Victim id.</summary>
    public EntityId Victim { get; }

    /// <summary>Victim generation the action was validated against.</summary>
    public long VictimGeneration { get; }

    /// <summary>Amount requested before pre-handlers.</summary>
    public double OriginalAmount { get; }

    /// <summary>Amount applied by the world; zero when nothing was committed.</summary>
    public double AppliedAmount { get; }

    /// <summary>Damage type after pre-handlers.</summary>
    public string DamageType { get; }

    /// <summary>Revision the action was validated/committed against.</summary>
    public Revision ExpectedRevision { get; }

    /// <summary>
    /// Victim revision after the action. For a commit this is the post-commit
    /// revision; otherwise it is the revision observed during validation (or
    /// <see cref="Revision.Initial"/> when none was observed).
    /// </summary>
    public Revision Revision { get; }

    /// <summary>Round epoch the action was validated against.</summary>
    public long RoundEpoch { get; }

    /// <summary>True when the committed damage killed the victim.</summary>
    public bool Killed { get; }

    /// <summary>True only when the world applied the damage.</summary>
    public bool Committed { get; }

    /// <summary>True when a pre-handler cancelled the action (no world write, no post event).</summary>
    public bool WasCancelled { get; }

    /// <summary>First cancellation reason, when <see cref="WasCancelled"/> is true.</summary>
    public string? CancelReason { get; }

    /// <summary>Pre-handlers invoked, in dispatch order.</summary>
    public IReadOnlyList<HandlerInvocation> BeforeHandlers { get; }

    /// <summary>Post-handlers invoked, in dispatch order (empty unless committed).</summary>
    public IReadOnlyList<HandlerInvocation> AfterHandlers { get; }

    /// <summary>Isolated handler exceptions from both phases, in dispatch order.</summary>
    public IReadOnlyList<EventFault> Faults { get; }

    /// <summary>
    /// True only when the damage was committed but the post-damage dispatch hit the
    /// per-bus reentrancy limit (<see cref="EventBus.MaxDispatchDepth"/>), so some or
    /// all post handlers did not run. The commit is not undone; this flag lets callers
    /// and tests observe the truncation. False on a normal commit and on every
    /// non-committed outcome.
    /// </summary>
    public bool PostDispatchTruncated { get; }
}
