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
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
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
