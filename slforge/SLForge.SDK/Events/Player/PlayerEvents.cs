using System.Numerics;

namespace SLForge.SDK.Events;

/// <summary>
/// Incarnation-bearing player identity carried by events. Unlike a raw
/// connection ID it stays unambiguous across connection-ID reuse and
/// reconnect: resolve it with <see cref="TryResolve"/> (deferred work must
/// re-resolve here instead of acting on copied IDs). Zero NetId/PlayerId/
/// Incarnation fields mean "not captured" and are not checked; a captured
/// nonzero field that no longer matches fails resolution. Handle-based
/// identity for live players is <see cref="PlayerIdentity"/>.
/// </summary>
public readonly record struct PlayerIncarnationIdentity(int ConnectionId, uint NetId, int PlayerId, ulong Incarnation)
{
    /// <summary>Connection ID (non-negative).</summary>
    public int ConnectionId { get; init; } = ConnectionId >= 0
        ? ConnectionId
        : throw new ArgumentOutOfRangeException(nameof(ConnectionId), "Connection ID must be non-negative");

    /// <summary>True when an incarnation was captured (non-zero); zero-incarnation identities match by connection only.</summary>
    public bool HasIncarnation => Incarnation != 0;

    /// <summary>True when both incarnation and net ID were captured; partial identities degrade to connection-only matching.</summary>
    public bool IsComplete => Incarnation != 0 && NetId != 0;

    /// <summary>Resolves the same player incarnation, requiring owner-command context.
    /// Returns false when gone or reused (out is default); context and native errors throw.</summary>
    public bool TryResolve(out Player player)
    {
        if (!Players.TryGetByConnectionId(ConnectionId, out player))
            return false;
        if (NetId != 0 && player.NetId != NetId
            || PlayerId != 0 && player.PlayerId != PlayerId
            || Incarnation != 0 && (!player.TryReadIncarnation(out var incarnation) || incarnation != Incarnation))
        {
            player = default;
            return false;
        }
        return true;
    }

    /// <summary>Resolves the same player incarnation; throws when gone or reused.</summary>
    public Player Resolve() => TryResolve(out var player) ? player
        : throw new GameEntityUnavailableException(
            $"Player for connection {ConnectionId} is no longer the incarnation captured by this identity");

    /// <summary>Captures this live player's current incarnation-bearing identity.</summary>
    public static bool TryCapture(Player player, out PlayerIncarnationIdentity identity)
    {
        if (!player.TryReadIncarnation(out var incarnation))
        {
            identity = default;
            return false;
        }
        identity = new(player.ConnectionId, player.NetId, player.PlayerId, incarnation);
        return true;
    }
}

/// <summary>
/// Player lifecycle identity as copied IDs. <see cref="PlayerIncarnation"/> distinguishes
/// a reused connection ID from the same player: deferred work must re-check it through
/// <see cref="TryGetPlayer"/> instead of acting on the raw connection ID.
/// </summary>
public sealed record PlayerEvent(int ConnectionId, uint NetId, int PlayerId, ulong PlayerIncarnation)
{
    /// <summary>Connection ID (non-negative; 0 is the legitimate host connection in tests).</summary>
    public int ConnectionId { get; init; } = ConnectionId >= 0
        ? ConnectionId
        : throw new ArgumentOutOfRangeException(nameof(ConnectionId), "Connection ID must be non-negative");

    /// <summary>This incarnation as a resolvable identity value.</summary>
    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);

    /// <summary>Resolves this player incarnation, requiring owner-command context.</summary>
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);

    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>
/// A role assignment about to commit, before any teardown of the old role.
/// Set <see cref="NewRole"/>/<see cref="SpawnFlags"/> to change the assignment
/// (re-validated by the host; unsupported replacements cancel) or call
/// <see cref="Cancel"/> to keep the current role. Fires for every cancellable
/// assignment path when handled — including round-start assignment. The
/// death-to-Spectator transition never fires it.
/// </summary>
/// <remarks>
/// Use the copied actor identity, <see cref="PreviousRole"/>, and <see cref="ChangeReason"/>
/// to decide. The callback does not grant live player access.
/// <see cref="NewRole"/>, <see cref="SpawnFlags"/>, and <see cref="Cancel"/> stage
/// changes only for the current assignment. If a handler throws or proposes values
/// outside the accepted role or flag representation, all of that handler's changes
/// are discarded. A previously accepted veto stays set. The host checks whether a
/// proposed role is supported before committing.
/// </remarks>
public sealed class BeforeRoleChangeEvent : ICancellableEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    /// <summary>
    /// Incarnation captured before the assignment. After a successful change, use the
    /// identity from <see cref="RoleChangedEvent"/> for later live work in a supported
    /// owner-command context. The old identity is not a live player reference.
    /// </summary>
    public ulong PlayerIncarnation { get; }
    public RoleTypeId PreviousRole { get; }
    public RoleTypeId NewRole { get; set; }
    public RoleSpawnFlags SpawnFlags { get; set; }
    public string ChangeReason { get; }
    public bool IsCancelled { get; private set; }
    public bool IsAllowed { get => !IsCancelled; set { if (!value) Cancel(); } }

    internal BeforeRoleChangeEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        RoleTypeId previousRole, RoleTypeId newRole, RoleSpawnFlags spawnFlags, string changeReason,
        bool cancelled = false)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ArgumentNullException.ThrowIfNull(changeReason);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        PreviousRole = previousRole;
        NewRole = newRole;
        SpawnFlags = spawnFlags;
        ChangeReason = changeReason;
        IsCancelled = cancelled;
    }

    /// <summary>Copied identity as of this decision, not a live player reference.</summary>
    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);

    /// <summary>Attempts to resolve the player in a supported owner-command context.
    /// Do not call this from the synchronous role decision; read the copied event data instead.</summary>
    /// <returns>False if the player is missing or its captured identity no longer matches
    /// or cannot be verified. This does not indicate a context refusal.</returns>
    /// <exception cref="GameApiUnavailableException">Live resolution is unavailable
    /// in this context or the host rejects reentry.</exception>
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);

    /// <summary>Resolves the player in a supported owner-command context.
    /// The synchronous role decision does not provide that context.</summary>
    /// <exception cref="GameApiUnavailableException">Live resolution is unavailable
    /// in this context or the host rejects reentry.</exception>
    /// <exception cref="GameEntityUnavailableException">The captured player is missing,
    /// its identity no longer matches, or its captured identity cannot be verified.</exception>
    public Player GetPlayer() => IncarnationIdentity.Resolve();

    public void Cancel() => IsCancelled = true;

    internal void RestoreState(RoleTypeId newRole, RoleSpawnFlags spawnFlags, bool cancelled)
    {
        NewRole = newRole;
        SpawnFlags = spawnFlags;
        IsCancelled = cancelled;
    }
}

/// <summary>
/// A player died (after-only; ragdoll/drops committed and health zeroed, the
/// spectator role transition follows). Fires for every kill path, before
/// <see cref="RoleChangedEvent"/> for the death transition.
/// </summary>
public sealed class PlayerDiedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    /// <summary>Attacker connection ID, when the damage had one. Not durable: prefer <see cref="AttackerIdentity"/>.</summary>
    public int? AttackerConnectionId { get; }
    /// <summary>Attacker incarnation captured at death, when an attacker exists.</summary>
    public PlayerIncarnationIdentity? AttackerIdentity { get; }
    public DamageKind Kind { get; }
    public DamageTranslation Translation { get; }
    /// <summary>Final damage amount after BeforeDamage adjustments (-1 is the instant-kill sentinel).</summary>
    public double Damage { get; }

    internal PlayerDiedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        int? attackerConnectionId, DamageKind kind, DamageTranslation translation, double damage,
        uint attackerNetId = 0, int attackerPlayerId = 0, ulong attackerIncarnation = 0)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        if (!double.IsFinite(damage))
            throw new ArgumentOutOfRangeException(nameof(damage), "Death damage must be finite");
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        AttackerConnectionId = attackerConnectionId;
        AttackerIdentity = attackerConnectionId is null ? null
            : new(attackerConnectionId.Value, attackerNetId, attackerPlayerId, attackerIncarnation);
        Kind = kind;
        Translation = translation;
        Damage = damage;
    }

    /// <summary>The victim incarnation as a resolvable identity value.</summary>
    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);

    /// <summary>Resolves the victim; false when gone or reused (out is default); context errors throw.</summary>
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);

    /// <summary>Resolves the victim; throws when gone or reused.</summary>
    public Player GetPlayer() => IncarnationIdentity.Resolve();

    /// <summary>Resolves the attacker incarnation captured at death; false when none or reused.</summary>
    public bool TryGetAttacker(out Player attacker)
    {
        if (AttackerIdentity is { } identity) return identity.TryResolve(out attacker);
        attacker = default;
        return false;
    }
}

/// <summary>Health increased through the central health setter (admin/plugin heals and add-health funnels).</summary>
public sealed class PlayerHealedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    /// <summary>Actual health gained after clamping.</summary>
    public float Amount { get; }
    public float HealthAfter { get; }

    internal PlayerHealedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        float amount, float healthAfter)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        if (!float.IsFinite(amount) || amount < 0)
            throw new ArgumentOutOfRangeException(nameof(amount), "Heal amount must be finite and non-negative");
        if (!float.IsFinite(healthAfter) || healthAfter < 0)
            throw new ArgumentOutOfRangeException(nameof(healthAfter), "Health after must be finite and non-negative");
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Amount = amount;
        HealthAfter = healthAfter;
    }

    /// <summary>The healed incarnation as a resolvable identity value.</summary>
    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);

    /// <summary>Resolves the healed player; false when gone or reused (out is default); context errors throw.</summary>
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);

    /// <summary>Resolves the healed player; throws when gone or reused.</summary>
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>
/// An effect's intensity changed through the central effects store
/// (admin/plugin entry points, SCP/item applications, expiry and role-change
/// resets). Hypothermia forced exposure follows the same contract.
/// </summary>
public sealed class EffectStateChangedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    /// <summary>Exact server effect name.</summary>
    public string EffectName { get; }
    /// <summary>Known typed effect for the name, or null for server-only effects.</summary>
    public EffectType? Effect => EffectNames.TryExact(EffectName);
    public byte Intensity { get; }
    public bool Enabled { get; }

    internal EffectStateChangedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        string effectName, byte intensity, bool enabled)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ArgumentNullException.ThrowIfNull(effectName);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        EffectName = effectName;
        Intensity = intensity;
        Enabled = enabled;
    }

    /// <summary>The subject incarnation as a resolvable identity value.</summary>
    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);

    /// <summary>Resolves the subject player; false when gone or reused (out is default); context errors throw.</summary>
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);

    /// <summary>Resolves the subject player; throws when gone or reused.</summary>
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>Immutable role snapshot, captured before dispatch. Not a live role handle.</summary>
public readonly record struct DamageRoleSnapshot(RoleTypeId Type, bool IsScp);

/// <summary>Victim data safe to read inside a synchronous decision without re-entering the game.</summary>
public readonly record struct DamagePlayerSnapshot(int PlayerId, DamageRoleSnapshot Role, bool IsGodModeEnabled);

/// <summary>
/// A damage attempt after server-side protection and before application.
/// <see cref="Damage"/> is the pre-armor base amount a replacement is
/// re-multiplied through; it may carry the -1 instant-kill sentinel exactly
/// as delivered by the host (replacements via <see cref="SetDamage"/> are
/// always validated ordinary damage). Staged rules: a handler that throws
/// has its partial mutations (including <see cref="Cancel"/>) rolled back;
/// <see cref="Cancel"/> is sticky across handlers and plugins.
/// </summary>
public sealed class BeforeDamageEvent : ICancellableEvent
{
    public const double MaxDamage = 1_000_000;
    /// <summary>Victim connection ID (not durable): prefer <see cref="VictimIdentity"/>.</summary>
    public int VictimConnectionId => VictimIdentity.ConnectionId;
    /// <summary>Attacker connection ID, when the damage has one. Not durable: prefer <see cref="AttackerIdentity"/>.</summary>
    public int? AttackerConnectionId => AttackerIdentity?.ConnectionId;
    /// <summary>Victim incarnation captured at dispatch.</summary>
    public PlayerIncarnationIdentity VictimIdentity { get; }
    /// <summary>Attacker incarnation captured at dispatch, when the damage has an attacker.</summary>
    public PlayerIncarnationIdentity? AttackerIdentity { get; }
    /// <summary>Base damage amount; -1 is the host instant-kill sentinel, preserved as delivered.</summary>
    public double Damage { get => amount; set => SetDamage(value); }
    double amount;
    // The immutable identities already carry connection/player IDs. Store
    // only the missing scalars; reading Player needs no allocation or FFI.
    private readonly RoleTypeId role;
    private readonly bool scp;
    private readonly bool god;
    public DamagePlayerSnapshot Player => new(VictimIdentity.PlayerId, new(role, scp), god);
    public bool IsInstantKill => amount == -1;
    /// <summary>Cancellation is sticky. Setting true cannot undo a prior handler's decision.</summary>
    public bool IsAllowed { get => !IsCancelled; set { if (!value) Cancel(); } }
    public bool IsCancelled { get; private set; }
    /// <summary>Damage handler kind of this attempt.</summary>
    public DamageKind Kind { get; }
    /// <summary>Death translation for Universal/Scp kinds; Unknown otherwise.</summary>
    public DamageTranslation Translation { get; }

    internal BeforeDamageEvent(int victim, int? attacker, double damage, bool cancelled = false,
        DamageKind kind = DamageKind.Universal, DamageTranslation translation = DamageTranslation.Unknown,
        uint attackerNetId = 0, int attackerPlayerId = 0, ulong attackerIncarnation = 0,
        uint victimNetId = 0, int victimPlayerId = 0, ulong victimIncarnation = 0,
        bool validateDamage = true, int victimRole = -1, bool victimIsScp = false, bool victimGodMode = false)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(victim);
        if (attacker is < 0)
            throw new ArgumentOutOfRangeException(nameof(attacker), "Attacker connection ID must be non-negative");
        if (validateDamage) ValidateDamage(damage);
        VictimIdentity = new(victim, victimNetId, victimPlayerId, victimIncarnation);
        AttackerIdentity = attacker is null ? null
            : new(attacker.Value, attackerNetId, attackerPlayerId, attackerIncarnation);
        role = (RoleTypeId)victimRole;
        scp = victimIsScp;
        god = victimGodMode;
        amount = damage;
        IsCancelled = cancelled;
        Kind = kind;
        Translation = translation;
    }

    /// <summary>Host construction preserving the raw amount (sentinels included).</summary>
    internal static BeforeDamageEvent FromHost(int victim, uint victimNetId, int victimPlayerId,
        ulong victimIncarnation, int? attacker, uint attackerNetId, int attackerPlayerId,
        ulong attackerIncarnation, double damage, bool cancelled,
        DamageKind kind, DamageTranslation translation,
        int victimRole = -1, bool victimIsScp = false, bool victimGodMode = false) =>
        new(victim, attacker, damage, cancelled, kind, translation,
            attackerNetId, attackerPlayerId, attackerIncarnation,
            victimNetId, victimPlayerId, victimIncarnation, validateDamage: false,
            victimRole, victimIsScp, victimGodMode);

    /// <summary>Resolves the victim incarnation captured at dispatch; false when gone or reused.
    /// Context and native errors throw.</summary>
    public bool TryGetVictim(out Player victim) => VictimIdentity.TryResolve(out victim);

    /// <summary>Resolves the attacker incarnation captured at dispatch; false when none or reused.
    /// Context and native errors throw.</summary>
    public bool TryGetAttacker(out Player attacker)
    {
        if (AttackerIdentity is { } identity) return identity.TryResolve(out attacker);
        attacker = default;
        return false;
    }

    public void SetDamage(double damage)
    {
        ValidateDamage(damage);
        amount = damage;
    }

    public void Cancel() => IsCancelled = true;

    internal void RestoreState(double damage, bool cancelled)
    {
        amount = damage;
        IsCancelled = cancelled;
    }

    private static void ValidateDamage(double damage)
    {
        if (!double.IsFinite(damage) || damage < 0 || damage > MaxDamage)
            throw new ArgumentOutOfRangeException(nameof(damage),
                $"Damage must be finite and within [0, {MaxDamage}]");
    }
}

/// <summary>Escape scenarios (`Scenario` wire values).</summary>
public enum EscapeScenario
{
    ClassD = 1,
    CuffedClassD = 2,
    Scientist = 3,
    CuffedScientist = 4,
}

/// <summary>
/// A player escaped through a surface exit and the escape role change
/// committed (after-only). Plugin-cancelled escapes never reach this event.
/// Fires at update end, so handlers observe it after the escape transition's
/// RoleChangeCompleted (key off change_reason "escape" there if needed).
/// </summary>
public sealed class PlayerEscapedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public EscapeScenario Scenario { get; }
    public RoleTypeId NewRole { get; }

    internal PlayerEscapedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        EscapeScenario scenario, RoleTypeId newRole)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Scenario = scenario;
        NewRole = newRole;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>
/// A player's position was overridden through the central teleport funnel
/// (after-only). Spawn placement does not raise this event; pocket-dimension
/// and SCP-914 moves do (they share the funnel).
/// </summary>
public sealed class PlayerTeleportedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    /// <summary>Server position before the teleport.</summary>
    public Vector3 From { get; }
    /// <summary>Server position applied by the teleport.</summary>
    public Vector3 To { get; }

    internal PlayerTeleportedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        Vector3 from, Vector3 to)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        if (!float.IsFinite(from.X) || !float.IsFinite(from.Y) || !float.IsFinite(from.Z))
            throw new ArgumentOutOfRangeException(nameof(from), "Teleport origin must be finite");
        if (!float.IsFinite(to.X) || !float.IsFinite(to.Y) || !float.IsFinite(to.Z))
            throw new ArgumentOutOfRangeException(nameof(to), "Teleport destination must be finite");
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        From = from;
        To = to;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>
/// A player was handcuffed (disarmed) by another player (after-only).
/// <see cref="AttackerIdentity"/> is the cuffing player when one is known
/// and still resolvable at dispatch; administrative cuffs have a null attacker.
/// </summary>
public sealed class PlayerHandcuffedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    /// <summary>Attacker connection ID, when the cuffing player is known. Not durable: prefer <see cref="AttackerIdentity"/>.</summary>
    public int? AttackerConnectionId { get; }
    /// <summary>Attacker incarnation resolved at dispatch, when known.</summary>
    public PlayerIncarnationIdentity? AttackerIdentity { get; }

    internal PlayerHandcuffedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        int? attackerConnectionId, uint attackerNetId = 0, int attackerPlayerId = 0, ulong attackerIncarnation = 0)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        AttackerConnectionId = attackerConnectionId;
        AttackerIdentity = attackerConnectionId is null ? null
            : new(attackerConnectionId.Value, attackerNetId, attackerPlayerId, attackerIncarnation);
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    /// <summary>Resolves the cuffed player; false when gone or reused (out is default); context errors throw.</summary>
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();

    /// <summary>Resolves the cuffing player; false when none or gone/reused.</summary>
    public bool TryGetAttacker(out Player attacker)
    {
        if (AttackerIdentity is { } identity) return identity.TryResolve(out attacker);
        attacker = default;
        return false;
    }
}

/// <summary>Why handcuffs were removed (wire values).</summary>
public enum HandcuffsRemovedCause
{
    VoluntaryRelease = 0,
    CustodyLapsed = 1,
    RoleChanged = 2,
    OwnerDisconnected = 3,
    AdminRelease = 4,
}

/// <summary>A player's handcuffs were removed (after-only).</summary>
public sealed class PlayerHandcuffsRemovedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public HandcuffsRemovedCause Cause { get; }

    internal PlayerHandcuffsRemovedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        HandcuffsRemovedCause cause)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Cause = cause;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>
/// A spectator's selected target changed (after-only; client-driven
/// selections only — automatic resets are silent).
/// </summary>
public sealed class SpectatingTargetChangedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    /// <summary>Previous target network id, 0 when there was none.</summary>
    public uint PreviousTargetNetId { get; }
    /// <summary>New target network id, 0 when the selection cleared.</summary>
    public uint NewTargetNetId { get; }
    /// <summary>New target incarnation identity, when the target player is known.</summary>
    public PlayerIncarnationIdentity? NewTargetIdentity { get; }
    /// <summary>Previous target incarnation identity, when known and resolvable at dispatch.</summary>
    public PlayerIncarnationIdentity? PreviousTargetIdentity { get; }

    internal SpectatingTargetChangedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint previousTargetNetId, uint newTargetNetId, PlayerIncarnationIdentity? newTargetIdentity,
        PlayerIncarnationIdentity? previousTargetIdentity)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        PreviousTargetNetId = previousTargetNetId;
        NewTargetNetId = newTargetNetId;
        NewTargetIdentity = newTargetIdentity;
        PreviousTargetIdentity = previousTargetIdentity;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();

    /// <summary>Resolves the new target; false when none or gone/reused.</summary>
    public bool TryGetNewTarget(out Player target)
    {
        if (NewTargetIdentity is { } identity) return identity.TryResolve(out target);
        target = default;
        return false;
    }

    /// <summary>Resolves the previous target; false when none or gone/reused.</summary>
    public bool TryGetPreviousTarget(out Player target)
    {
        if (PreviousTargetIdentity is { } identity) return identity.TryResolve(out target);
        target = default;
        return false;
    }
}

/// <summary>Voice chat channels (`VoiceChat.VoiceChatChannel` wire values).</summary>
public enum VoiceChannel
{
    Proximity = 1,
    Radio = 2,
    ScpChat = 3,
    Spectator = 4,
    RoundSummary = 5,
    Intercom = 6,
    Mimicry = 7,
    Scp1576 = 8,
    PreGameLobby = 9,
    Scp1507 = 10,
}

/// <summary>A player's transmitting voice channel changed (after-only, edge-triggered per voice frame; resuming speech after an idle gap re-fires even on the same channel).</summary>
public sealed class VoiceChannelChangedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public VoiceChannel Channel { get; }

    internal VoiceChannelChangedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        VoiceChannel channel)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Channel = channel;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>A player's voice mute flags changed (after-only).</summary>
public sealed class MuteFlagsChangedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public VoiceMuteFlags Flags { get; }

    internal MuteFlagsChangedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        VoiceMuteFlags flags)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Flags = flags;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>A player began transmitting voice after being silent (after-only, edge-triggered at transmission start).</summary>
public sealed class VoiceStartedTransmittingEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }

    internal VoiceStartedTransmittingEvent(int connectionId, uint netId, int playerId, ulong incarnation)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>
/// A custom effect application was proposed (before-only, cancellable).
/// Intensity/duration/heal may be adjusted per handler (staged rules: a
/// throwing handler's partial mutations, including Cancel, roll back.
/// When a handler leaves other values invalid, those values are restored;
/// a valid Cancel from that handler remains sticky and commits.
/// </summary>
public sealed class BeforeCustomEffectAppliedEvent : ICancellableEvent
{
    public const float MaxIntensity = 10000f;
    public const float MaxDurationSeconds = 3600f;
    public const float MaxHealPerSecond = 1000f;

    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public string TypeId { get; }
    public float Intensity { get; private set; }
    public float DurationSeconds { get; private set; }
    public float HealPerSecond { get; private set; }
    public bool IsCancelled { get; private set; }
    public bool IsAllowed { get => !IsCancelled; set { if (!value) Cancel(); } }

    internal BeforeCustomEffectAppliedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        string typeId, float intensity, float durationSeconds, float healPerSecond, bool cancelled = false)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ArgumentException.ThrowIfNullOrEmpty(typeId);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        TypeId = typeId;
        Intensity = intensity;
        DurationSeconds = durationSeconds;
        HealPerSecond = healPerSecond;
        IsCancelled = cancelled;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();

    public void SetIntensity(float intensity)
    {
        if (!float.IsFinite(intensity) || intensity < 0 || intensity > MaxIntensity)
            throw new ArgumentOutOfRangeException(nameof(intensity));
        Intensity = intensity;
    }

    public void SetDurationSeconds(float durationSeconds)
    {
        if (!float.IsFinite(durationSeconds) || durationSeconds <= 0 || durationSeconds > MaxDurationSeconds)
            throw new ArgumentOutOfRangeException(nameof(durationSeconds));
        DurationSeconds = durationSeconds;
    }

    public void SetHealPerSecond(float healPerSecond)
    {
        if (!float.IsFinite(healPerSecond) || healPerSecond < 0 || healPerSecond > MaxHealPerSecond)
            throw new ArgumentOutOfRangeException(nameof(healPerSecond));
        HealPerSecond = healPerSecond;
    }

    public void Cancel() => IsCancelled = true;

    internal void RestoreState(float intensity, float durationSeconds, float healPerSecond, bool cancelled)
    {
        Intensity = intensity;
        DurationSeconds = durationSeconds;
        HealPerSecond = healPerSecond;
        IsCancelled = cancelled;
    }
}

/// <summary>A custom effect was applied to a player (after-only).</summary>
public sealed class CustomEffectAppliedEvent
{
    /// <summary>Resolve on the owner thread, e.g. in RunOnServerAsync, not inside the callback.</summary>
    public bool TryGetInstance(out Features.Effects.CustomEffectInstance instance)
    {
        instance = default;
        if (!TryGetPlayer(out var player)) return false;
        var current = new Features.Effects.CustomEffectInstance(player, PlayerIncarnation, InstanceGeneration, TypeId);
        if (!current.Exists) return false;
        instance = current;
        return true;
    }

    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public string TypeId { get; }
    public ulong InstanceGeneration { get; }
    public float Intensity { get; }
    public float DurationSeconds { get; }

    internal CustomEffectAppliedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        string typeId, ulong instanceGeneration, float intensity, float durationSeconds)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ArgumentException.ThrowIfNullOrEmpty(typeId);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        TypeId = typeId;
        InstanceGeneration = instanceGeneration;
        Intensity = intensity;
        DurationSeconds = durationSeconds;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>Why a custom effect instance ended (wire values).</summary>
public enum CustomEffectRemovedCause
{
    Manual = 0,
    Expired = 1,
    RoleChanged = 2,
    Disconnected = 3,
    OwnerUnloaded = 4,
    RoundRestarted = 5,
}

/// <summary>A custom effect instance ended (after-only).</summary>
public sealed class CustomEffectRemovedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public string TypeId { get; }
    public ulong InstanceGeneration { get; }
    public CustomEffectRemovedCause Cause { get; }

    internal CustomEffectRemovedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        string typeId, ulong instanceGeneration, CustomEffectRemovedCause cause)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ArgumentException.ThrowIfNullOrEmpty(typeId);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        TypeId = typeId;
        InstanceGeneration = instanceGeneration;
        Cause = cause;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>A custom effect ticked (after-only, at the type's tick interval).</summary>
public sealed class CustomEffectTickedEvent
{
    /// <summary>Resolve on the owner thread, e.g. in RunOnServerAsync, not inside the callback.</summary>
    public bool TryGetInstance(out Features.Effects.CustomEffectInstance instance)
    {
        instance = default;
        if (!TryGetPlayer(out var player)) return false;
        var current = new Features.Effects.CustomEffectInstance(player, PlayerIncarnation, InstanceGeneration, TypeId);
        if (!current.Exists) return false;
        instance = current;
        return true;
    }

    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public string TypeId { get; }
    public ulong InstanceGeneration { get; }
    public float Intensity { get; }
    public float RemainingSeconds { get; }

    internal CustomEffectTickedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        string typeId, ulong instanceGeneration, float intensity, float remainingSeconds)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ArgumentException.ThrowIfNullOrEmpty(typeId);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        TypeId = typeId;
        InstanceGeneration = instanceGeneration;
        Intensity = intensity;
        RemainingSeconds = remainingSeconds;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}
