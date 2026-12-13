namespace SLForge.SDK.Features.Players;

/// <summary>Captured IDs and handle. Safe to copy, but not proof that the player is still present.</summary>
public readonly record struct PlayerIdentity(EntityHandle Handle, int ConnectionId, uint NetId, int PlayerId);

/// <summary>
/// Immutable value snapshot of the fields exposed by ABI 2. Contains no live world reference.
/// May be passed to a background calculation; applying changes still requires the owner
/// context and handle validation. No tick ID, role, authentication state or position is supplied.
/// </summary>
public readonly record struct PlayerSnapshot(PlayerIdentity Identity, float Health)
{
    public EntityHandle Handle => Identity.Handle;
    public int ConnectionId => Identity.ConnectionId;
    public uint NetId => Identity.NetId;
    public int PlayerId => Identity.PlayerId;
}
