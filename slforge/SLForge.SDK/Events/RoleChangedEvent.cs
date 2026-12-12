namespace SLForge.SDK.Events;

/// <summary>
/// Completed role assignment, including same-role reassignment. Carries copied identity
/// values only; live Game API is unavailable during dispatch. To act on the player
/// afterwards, queue an owner command (for example RunOnServerAsync)
/// and resolve it there with <see cref="TryGetPlayer"/>: <see cref="PlayerIncarnation"/>
/// is re-checked, so a connection ID reused by a later player never matches.
/// </summary>
public sealed record RoleChangedEvent(int ConnectionId, uint NetId, int PlayerId,
    RoleTypeId PreviousRole, RoleTypeId NewRole, RoleSpawnFlags SpawnFlags, ulong PlayerIncarnation)
{
    /// <summary>
    /// Resolves the player this event describes, requiring owner-command context.
    /// Returns false when the player left, reconnected as a new incarnation, or the
    /// recorded incarnation no longer matches. Context errors still throw.
    /// </summary>
    public bool TryGetPlayer(out Player player)
    {
        if (!Players.TryGetByConnectionId(ConnectionId, out player))
            return false;
        if (!player.TryReadIncarnation(out var incarnation) || incarnation != PlayerIncarnation)
        {
            player = default;
            return false;
        }
        return true;
    }

    /// <summary>Resolves the player this event describes; throws when it is no longer the same incarnation.</summary>
    public Player GetPlayer() => TryGetPlayer(out var player) ? player
        : throw new GameEntityUnavailableException(
            $"Player for connection {ConnectionId} is no longer the incarnation reported by this event");
}
