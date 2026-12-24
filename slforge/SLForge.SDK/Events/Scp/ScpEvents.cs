using SLForge.SDK.Features.Roles;

namespace SLForge.SDK.Events;

/// <summary>
/// An SCP role ability was invoked (after-only; payload parsed, before the
/// role's handler runs). <see cref="AbilityIndex"/> is the subroutine index
/// for the role.
/// </summary>
public sealed class AbilityUsedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public RoleTypeId Role { get; }
    public int AbilityIndex { get; }

    internal AbilityUsedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        RoleTypeId role, int abilityIndex)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Role = role;
        AbilityIndex = abilityIndex;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>
/// A victim was captured into SCP-106's pocket dimension (after-only).
/// <see cref="AttackerIdentity"/> is the capturing SCP-106 when one is known
/// and still resolvable at dispatch; admin captures have a null attacker.
/// </summary>
public sealed class PocketDimensionCapturedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    /// <summary>Attacker connection ID, when a capturing SCP-106 is known. Not durable: prefer <see cref="AttackerIdentity"/>.</summary>
    public int? AttackerConnectionId { get; }
    /// <summary>Attacker incarnation resolved at dispatch, when known.</summary>
    public PlayerIncarnationIdentity? AttackerIdentity { get; }

    internal PocketDimensionCapturedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        int? attackerConnectionId, uint attackerNetId = 0, int attackerPlayerId = 0, ulong attackerIncarnation = 0)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        AttackerConnectionId = attackerConnectionId;
        AttackerIdentity = attackerConnectionId is null ? null
            : new(attackerConnectionId.Value, attackerNetId, attackerPlayerId, attackerIncarnation);
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    /// <summary>Resolves the captive; false when gone or reused (out is default); context errors throw.</summary>
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();

    /// <summary>Resolves the capturing SCP-106; false when none or gone/reused.</summary>
    public bool TryGetAttacker(out Player attacker)
    {
        if (AttackerIdentity is { } identity) return identity.TryResolve(out attacker);
        attacker = default;
        return false;
    }
}

/// <summary>A captive escaped the pocket dimension back to the facility (after-only).</summary>
public sealed class PocketDimensionEscapedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }

    internal PocketDimensionEscapedEvent(int connectionId, uint netId, int playerId, ulong incarnation)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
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
/// A captive's escape failed: pocket decay killed them (after-only; the
/// death itself also raises PlayerDied).
/// </summary>
public sealed class PocketDimensionFailedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }

    internal PocketDimensionFailedEvent(int connectionId, uint netId, int playerId, ulong incarnation)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}
