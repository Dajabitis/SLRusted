using System;
using System.Collections.Generic;
using System.Threading;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Results;
using SLForge.NextGen.Runtime.Threading;

namespace SLForge.NextGen.Runtime.Hosting;

/// <summary>
/// Opt-in, proposal-only bridge between the native Greenfield BeforeDamage ingress
/// and the NextGen <see cref="EventBus"/>. It is also the production registration
/// surface: the host and plugin bootstrap code register NextGen handlers through
/// <see cref="Register"/> at startup, and the host registers its legacy compatibility
/// row through <see cref="RegisterLegacyCompatibility"/>.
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
/// <b>No post event from this bridge.</b> This bridge never emits
/// <c>AfterDamage</c>; a post event is only truthful after native code has applied
/// the committed amount and can report authoritative values. Stage 3 adds a native
/// post-commit hook that reports exactly those values; the host forwards that native
/// report through <see cref="NextGenAfterDamageDispatcher"/>, which uses the native
/// damage id for correlation and never synthesizes a second event. The post route is
/// additive and default-off (<c>SLFORGE_PRIVATE_AFTER_DAMAGE=1</c> plus a successful
/// NextGen activation); this bridge does not own it.
/// </para>
/// <para>
/// <b>Failure policy.</b> Dispatch faults are already isolated per handler by the
/// event bus and are reported in <see cref="BeforeDamageProposalResult.HandlerFaults"/>;
/// the remaining accepted proposal is returned. A depth overflow, an owner-thread
/// violation, or a final amount a handler changed into an invalid value (not equal
/// to the seed, outside [0, <see cref="MaxDamageAmount"/>], or non-finite) fails the
/// bridge with a typed status. The host ingress does not drop legacy subscribers on
/// a failed bridge: it logs the failure, discards the failed NextGen result, keeps
/// the original seed values and still runs the authentic legacy loop, so the native
/// side receives one coherent decision and applies it once.
/// </para>
/// <para>
/// <b>Activation and compatibility (Stage 3).</b> The Greenfield host creates this
/// bridge when <c>SLFORGE_NEXTGEN_BEFORE_DAMAGE=1</c> and, at the same instant,
/// registers the production <c>legacy-compat</c> row through
/// <see cref="RegisterLegacyCompatibility"/>. The host then runs the NextGen
/// pre-dispatch and, within the same managed pre-damage path, the existing legacy
/// SDK damage loop with the resulting amount and cancellation. Thus:
/// <list type="bullet">
/// <item>ON never silently drops legacy damage subscribers;</item>
/// <item>zero NextGen handlers under ON still reaches the legacy loop (no bypass);</item>
/// <item>the native side applies exactly one final proposal once.</item>
/// </list>
/// <see cref="HandlerInventory"/> exposes both the legacy-compat row and every
/// registered NextGen handler, with the registration source. A plugin that registers
/// a NextGen handler should retire its legacy subscription for the same concern;
/// registering both is an intentional double invocation, not a host bug.
/// A bridge constructed directly without <see cref="RegisterLegacyCompatibility"/>
/// (tests, future standalone hosts) has no legacy composition, and its
/// <see cref="HandlerInventory"/> shows that plainly.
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
    private readonly List<BeforeDamageHandlerInfo> _inventory = new();
    private readonly List<string> _registrationLog = new();
    private readonly object _gate = new();

    /// <summary>Creates the bridge over an existing bus.</summary>
    public ProposalOnlyBeforeDamageBridge(EventBus bus)
    {
        Bus = bus ?? throw new ArgumentNullException(nameof(bus));
    }

    /// <summary>
    /// The NextGen bus whose BeforeDamage channel is dispatched. Exposed so the
    /// NextGen plugin host (or tests) can register handlers with an
    /// <see cref="IEventOwner"/>; production registration should go through
    /// <see cref="Register"/> so the handler appears in the inventory.
    /// </summary>
    public EventBus Bus { get; }

    /// <summary>
    /// Registers a NextGen BeforeDamage handler for the lifetime of <paramref name="owner"/>.
    /// Intended to be called once at host/plugin startup. The call is logged and appears
    /// in <see cref="HandlerInventory"/>; a plugin that registers here is expected to
    /// retire its legacy BeforeDamage subscription for the same concern.
    /// </summary>
    /// <exception cref="ArgumentNullException">Owner or handler is null.</exception>
    public void Register(
        IEventOwner owner,
        SLForge.NextGen.Runtime.Events.EventHandler<BeforeDamageArgs> handler,
        int priority = 0,
        string? handlerName = null,
        string source = "plugin") =>
        RegisterTracked(owner, handler, priority, handlerName, source);

    /// <summary>
    /// Registers a NextGen BeforeDamage handler and returns its lifecycle handle.
    /// The supported plugin path (<c>INextGenPluginRegistration</c>) uses this so
    /// unloading the plugin generation both revokes the bus subscription and removes
    /// the handler from <see cref="HandlerInventory"/>.
    /// </summary>
    internal IDisposable RegisterTracked(
        IEventOwner owner,
        SLForge.NextGen.Runtime.Events.EventHandler<BeforeDamageArgs> handler,
        int priority,
        string? handlerName,
        string source)
    {
        ArgumentNullException.ThrowIfNull(owner);
        ArgumentNullException.ThrowIfNull(handler);
        string name = string.IsNullOrWhiteSpace(handlerName) ? handler.Method.Name : handlerName!;
        EventSubscription subscription = Bus.SubscribeBeforeDamage(owner, handler, priority, name);
        var row = new BeforeDamageHandlerInfo(name, source, priority, BeforeDamageHandlerKind.NextGen, owner.PluginId, owner.Generation);
        string description = string.Create(
            System.Globalization.CultureInfo.InvariantCulture,
            $"{name} (plugin={owner.PluginId}, generation={owner.Generation}, priority={priority}, source={source})");
        lock (_gate)
        {
            _inventory.Add(row);
            _registrationLog.Add("nextgen-handler: " + description);
        }
        return new Registration(this, row, subscription);
    }

    private void Release(BeforeDamageHandlerInfo row)
    {
        lock (_gate) _inventory.Remove(row);
    }

    private sealed class Registration : IDisposable
    {
        private ProposalOnlyBeforeDamageBridge? bridge;
        private BeforeDamageHandlerInfo? row;
        private EventSubscription? subscription;

        internal Registration(ProposalOnlyBeforeDamageBridge bridge, BeforeDamageHandlerInfo row, EventSubscription subscription)
        {
            this.bridge = bridge;
            this.row = row;
            this.subscription = subscription;
        }

        public void Dispose()
        {
            ProposalOnlyBeforeDamageBridge? owner = Interlocked.Exchange(ref bridge, null);
            if (owner is null) return;
            EventSubscription? live = Interlocked.Exchange(ref subscription, null);
            BeforeDamageHandlerInfo? recorded = Interlocked.Exchange(ref row, null);
            live?.Dispose();
            if (recorded is not null) owner.Release(recorded);
        }
    }

    /// <summary>
    /// Registers the host's single legacy compatibility row. This does not subscribe
    /// on the bus: the host runs the authentic legacy loop itself, after the NextGen
    /// dispatch, through the same managed pre-damage path. The row is still recorded
    /// so activation is never silent. Called by the host only after the bridge and its
    /// registration have been created; a failed host registration falls back to the
    /// direct legacy path.
    /// </summary>
    public void RegisterLegacyCompatibility(string handlerName = "legacy-compat")
    {
        if (string.IsNullOrWhiteSpace(handlerName)) throw new ArgumentException("A handler name is required.", nameof(handlerName));
        lock (_gate)
        {
            foreach (BeforeDamageHandlerInfo entry in _inventory)
            {
                if (entry.Kind == BeforeDamageHandlerKind.LegacyCompatibility)
                    throw new InvalidOperationException("The legacy compatibility handler is already registered.");
            }
            _inventory.Add(new BeforeDamageHandlerInfo(handlerName!, "host", int.MaxValue, BeforeDamageHandlerKind.LegacyCompatibility, "host", 0));
            _registrationLog.Add("legacy-compat: " + handlerName);
        }
    }

    /// <summary>
    /// Snapshot of registered NextGen handlers and the host legacy-compat row.
    /// The legacy row is always last (priority <see cref="int.MaxValue"/>), matching
    /// its execution after the NextGen dispatch.
    /// </summary>
    public IReadOnlyList<BeforeDamageHandlerInfo> HandlerInventory
    {
        get { lock (_gate) return _inventory.ToArray(); }
    }

    /// <summary>Number of rows in <see cref="HandlerInventory"/>, including the legacy-compat row.</summary>
    public int HandlerCount { get { lock (_gate) return _inventory.Count; } }

    /// <summary>True when the host registered its single legacy compatibility row.</summary>
    public bool HasLegacyCompatibility
    {
        get
        {
            lock (_gate)
            {
                foreach (BeforeDamageHandlerInfo entry in _inventory)
                    if (entry.Kind == BeforeDamageHandlerKind.LegacyCompatibility) return true;
                return false;
            }
        }
    }

    /// <summary>
    /// Append-only registration log for startup diagnostics. It records every
    /// NextGen registration and the legacy-compat registration so a plugin present
    /// in both models is diagnosable; it is not an event history.
    /// </summary>
    public IReadOnlyList<string> RegistrationLog
    {
        get { lock (_gate) return _registrationLog.ToArray(); }
    }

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

/// <summary>Which handler model a <see cref="BeforeDamageHandlerInfo"/> row describes.</summary>
public enum BeforeDamageHandlerKind
{
    /// <summary>A handler subscribed directly on the NextGen bus through <see cref="ProposalOnlyBeforeDamageBridge.Register"/>.</summary>
    NextGen,

    /// <summary>The host's single adapter for the authentic legacy SDK damage loop, executed after the NextGen dispatch.</summary>
    LegacyCompatibility,
}

/// <summary>One visible registration row in <see cref="ProposalOnlyBeforeDamageBridge.HandlerInventory"/>.</summary>
public sealed class BeforeDamageHandlerInfo
{
    internal BeforeDamageHandlerInfo(string name, string source, int priority, BeforeDamageHandlerKind kind, string ownerPluginId, long ownerGeneration)
    {
        Name = name;
        Source = source;
        Priority = priority;
        Kind = kind;
        OwnerPluginId = ownerPluginId;
        OwnerGeneration = ownerGeneration;
    }

    /// <summary>Handler name (the bus registration name or the legacy-compat row name).</summary>
    public string Name { get; }

    /// <summary>Registration source; <c>host</c> for the legacy-compat row, otherwise the caller-supplied source.</summary>
    public string Source { get; }

    /// <summary>NextGen dispatch priority; the legacy-compat row uses <see cref="int.MaxValue"/> because it runs last.</summary>
    public int Priority { get; }

    /// <summary>Handler model represented by this row.</summary>
    public BeforeDamageHandlerKind Kind { get; }

    /// <summary>Owning plugin id for a NextGen handler; <c>host</c> for the legacy-compat row.</summary>
    public string OwnerPluginId { get; }

    /// <summary>Owner generation for a NextGen handler; 0 for the legacy-compat row.</summary>
    public long OwnerGeneration { get; }
}
