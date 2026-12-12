using System.Numerics;

namespace SLForge.SDK;

/// <summary>Role-backed position access, not an arbitrary Unity transform.</summary>
public readonly struct PlayerMovement
{
    public EntityHandle Handle { get; }
    internal PlayerMovement(EntityHandle handle) => Handle = handle;

    /// <summary>Stored role pose; not the camera or a valid world pose for every role.</summary>
    public Vector3 StoredPosition => PlayerStateSnapshot.RoleOf(SlForgeGame.ReadPlayerState(Handle)).StoredPosition;
    public float StoredYaw => SlForgeGame.ReadPlayerState(Handle).Yaw;

    /// <summary>Uses the authoritative Session teleport path. False for stale or unsupported role.</summary>
    public bool TryTeleport(Vector3 position) => SlForgeGame.TryTeleportPlayer(Handle, position);
    public void Teleport(Vector3 position)
    {
        if (!TryTeleport(position))
            throw new GameEntityUnavailableException("Player is unavailable or its role does not support teleport");
    }
}
