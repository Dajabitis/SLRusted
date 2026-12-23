using System;
using System.Threading;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Results;
using SLForge.NextGen.Runtime.Threading;

namespace SLForge.NextGen.Runtime.Hosting;

/// <summary>
/// Opt-in, proposal-only bridge between the native Greenfield BeforeDamage ingress
/// and the NextGen <see cref="EventBus"/>.
/// </summary>
/// <remarks>
/// <para>
/// <b>Single ownership.</b> Native Rust game logic remains the only authority for
/// hit points and damage application. This bridge never reads a health store,
/// never calls an <c>IDamageWorld</c>, and never commits damage. It dispatches the
/// NextGen <see cref="BeforeDamageArgs"/> pre-phase and returns the resulting
/// proposal (amount, cancellation) so the native side can apply its own decision.
/// There is no C# mirror of the world state and no second apply.
/// </para>
/// <para>
/// <b>No post event.</b> The native side has no AfterDamage hook yet, so this
/// bridge deliberately does not emit <c>AfterDamage</c>. A NextGen post event is
/// only truthful after native code has applied the committed amount and can report
/// authoritative values (applied amount, post-apply revision/health, killed flag).
/// Emitting one here would fabricate post state. Host AfterDamage integration
/// therefore requires a native post-apply callback; until then only the pre-phase
/// is bridged.
/// </para>
/// <para>
/// <b>Failure policy.</b> Dispatch faults are already isolated per handler by the
/// event bus and are reported in <see cref="BeforeDamageProposalResult.HandlerFaults"/>;
/// the remaining accepted proposal is returned. A depth overflow, an owner-thread
/// violation, or a final amount a handler changed into an invalid value (not equal
/// to the seed, outside [0, <see cref="MaxDamageAmount"/>], or non-finite) fails the
/// bridge with a typed status. The host ingress maps a failed bridge to a non-Ok
/// decision so the native side keeps its own proposal and applies it once.
/// </para>
/// <para>
/// <b>Activation status / deployment warning.</b> The Greenfield host creates this
/// bridge when <c>SLFORGE_NEXTGEN_BEFORE_DAMAGE=1</c>, but no production code registers
/// NextGen damage handlers on <see cref="Bus"/> yet; today only tests (and the future
/// NextGen plugin host) can subscribe. With the flag ON and zero registered handlers,
/// the dispatch completes with the native seed proposal unchanged (and any native
/// seed cancellation preserved), the legacy SDK damage subscriber loop is skipped, and
/// the native side applies the proposal exactly once. Do not enable the flag in
/// production until the NextGen handler host is wired, or legacy pre-damage handlers
/// will silently stop receiving events.
/// </para>
/// <para>
/// <b>Identity.</b> The host maps victim/attacker through
/// <see cref="HostCombatantIdentity.FromHost"/>: durable identity fields
/// (player id, network id, incarnation) are hashed into the opaque
/// <see cref="EntityId"/>; the ephemeral connection id is used only as a documented
/// fallback when no durable field was captured. See that type for the exact
/// convention and limits.
/// </para>
/// <para>
/// <b>Threading.</b> Dispatch is synchronous on the native owner thread. The bus
/// may be constructed with an <see cref="OwnerThreadGuard"/> to enforce that.
/// </para>
/// </remarks>
public sealed class ProposalOnlyBeforeDamageBridge
{
    /// <summary>
    /// Environment variable that opts the Greenfield host into NextGen BeforeDamage
    /// handling. Accepted value: <c>"1"</c>; anything else (or unset) keeps the
    /// legacy handler path. Default OFF.
    /// </summary>
    public const string EnvironmentFlag = "SLFORGE_NEXTGEN_BEFORE_DAMAGE";

    /// <summary>
    /// Upper bound for a handler-adjusted amount, matching the legacy
    /// <c>BeforeDamageEvent.MaxDamage</c> contract. A seed value is passed through
    /// untouched (including the native -1 sentinel).
    /// </summary>
    public const double MaxDamageAmount = 1_000_000d;

    private long _nextDamageId;

    /// <summary>Creates the bridge over an existing bus.</summary>
    public ProposalOnlyBeforeDamageBridge(EventBus bus)
    {
        Bus = bus ?? throw new ArgumentNullException(nameof(bus));
    }

    /// <summary>
    /// The NextGen bus whose BeforeDamage channel is dispatched. Exposed so the
    /// NextGen plugin host (or tests) can register handlers with an
    /// <see cref="IEventOwner"/>; the bridge itself never registers handlers.
    /// </summary>
    public EventBus Bus { get; }

    /// <summary>
    /// Dispatches one pre-damage proposal and returns the handlers' decision.
    /// </summary>
    /// <param name="victim">Opaque native victim identity; no C# health state is read.</param>
    /// <param name="attacker">Opaque native attacker identity, or <see cref="EntityId.None"/>.</param>
    /// <param name="seedAmount">Native proposed amount; -1 is passed through when handlers leave it unchanged.</param>
    /// <param name="seedCancelled">Native cancellation already decided before this proposal.</param>
    /// <param name="damageType">Damage/cause label for handlers.</param>
    /// <param name="damageId">Optional correlation id; generated when null or blank.</param>
    public BeforeDamageProposalResult Propose(
        EntityId victim,
        EntityId attacker,
        double seedAmount,
        bool seedCancelled,
        string damageType,
        string? damageId = null)
    {
        ArgumentNullException.ThrowIfNull(damageType);
        if (string.IsNullOrWhiteSpace(damageId))
        {
            damageId = "host-dmg-" + Interlocked.Increment(ref _nextDamageId).ToString("D8");
        }

        var args = new BeforeDamageArgs(damageId, victim, attacker, seedAmount, damageType);
        // Make an already-decided native veto visible and sticky to handlers, matching
        // the legacy event contract where the seeded cancellation is part of the event.
        if (seedCancelled) args.Cancel("native-before-damage");
        BeforeDamageDispatch report;
        try
        {
            report = Bus.BeforeDamage.Dispatch(args);
        }
        catch (OwnerThreadViolationException error)
        {
            return BeforeDamageProposalResult.Failed(
                OperationStatus.Rejected,
                OperationError.Create(ErrorCode.OwnerThreadViolation, error.Message),
                seedAmount,
                seedCancelled);
        }

        if (report.DepthExceeded)
        {
            return BeforeDamageProposalResult.Failed(
                OperationStatus.CallbackDepthExceeded,
                OperationError.Create(
                    ErrorCode.CallbackDepthExceeded,
                    "The NextGen BeforeDamage dispatch depth limit was reached; the native proposal is unchanged.",
                    "maxDepth", EventBus.MaxDispatchDepth.ToString(System.Globalization.CultureInfo.InvariantCulture)),
                seedAmount,
                seedCancelled);
        }

        double finalAmount = report.Args.Amount;
        // Mirrors the native/legacy contract: an untouched seed (including the -1
        // sentinel) is always legal; a handler-modified value must be finite and in
        // [0, MaxDamageAmount]. Zero remains a valid proposal.
        if (!finalAmount.Equals(seedAmount) &&
            (double.IsNaN(finalAmount) || double.IsInfinity(finalAmount) ||
             finalAmount < 0d || finalAmount > MaxDamageAmount))
        {
            return BeforeDamageProposalResult.Failed(
                OperationStatus.ValidationFailed,
                OperationError.Create(
                    ErrorCode.ValidationFailed,
                    $"A NextGen BeforeDamage handler changed the amount to {finalAmount}, which is not a finite " +
                    $"value in [0, {MaxDamageAmount}]. The native proposal is used unchanged.",
                    "victim", victim.Value.ToString(System.Globalization.CultureInfo.InvariantCulture)),
                seedAmount,
                seedCancelled);
        }

        return BeforeDamageProposalResult.Accepted(
            finalAmount,
            seedCancelled || report.Args.IsCancelled,
            report.Invocations.Count,
            report.Faults.Count);
    }
}

/// <summary>
/// Outcome of one proposal-only NextGen BeforeDamage dispatch. Success carries the
/// proposal native code may apply; failure carries a typed reason and the unchanged
/// seed proposal, and native must not treat it as a NextGen decision.
/// </summary>
public sealed class BeforeDamageProposalResult
{
    private BeforeDamageProposalResult(
        bool succeeded,
        double damage,
        bool cancelled,
        int handlerInvocations,
        int handlerFaults,
        OperationStatus status,
        OperationError? error)
    {
        Succeeded = succeeded;
        Damage = damage;
        Cancelled = cancelled;
        HandlerInvocations = handlerInvocations;
        HandlerFaults = handlerFaults;
        Status = status;
        Error = error;
    }

    /// <summary>True when the proposal was produced by a complete NextGen dispatch.</summary>
    public bool Succeeded { get; }

    /// <summary>Proposed amount for native to apply; the seed on failure.</summary>
    public double Damage { get; }

    /// <summary>Sticky cancellation: native veto or a NextGen handler veto; the seed value on failure.</summary>
    public bool Cancelled { get; }

    /// <summary>Handlers invoked during the pre-dispatch, including ones that faulted.</summary>
    public int HandlerInvocations { get; }

    /// <summary>Isolated handler faults; dispatch still succeeded when this is non-zero.</summary>
    public int HandlerFaults { get; }

    /// <summary>Typed status; <see cref="OperationStatus.Applied"/> for a successful proposal.</summary>
    public OperationStatus Status { get; }

    /// <summary>Typed failure detail when <see cref="Succeeded"/> is false.</summary>
    public OperationError? Error { get; }

    internal static BeforeDamageProposalResult Accepted(
        double damage, bool cancelled, int handlerInvocations, int handlerFaults) =>
        new(true, damage, cancelled, handlerInvocations, handlerFaults, OperationStatus.Applied, null);

    internal static BeforeDamageProposalResult Failed(
        OperationStatus status, OperationError error, double seedAmount, bool seedCancelled) =>
        new(false, seedAmount, seedCancelled, 0, 0, status, error);
}
