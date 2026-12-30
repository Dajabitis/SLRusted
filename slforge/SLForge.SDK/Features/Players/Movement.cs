using System.Numerics;

namespace SLForge.SDK.Features.Players;

/// <summary>Role-backed position access, not an arbitrary Unity transform.</summary>
public readonly struct Movement : IEquatable<Movement>
{
    public EntityHandle Handle { get; }
    internal Movement(EntityHandle handle) => Handle = handle;

    /// <summary>Whether the host offers the optional copied Ready-player view read.</summary>
    public static bool SupportsEffectiveViewPosition => SlForgeGame.HasPlayerViewApiV1;

    /// <summary>
    /// Copies this Ready player's effective server-side role position, or that of its
    /// current player spectating target. Missing or non-player targets use the player's
    /// own stored role position. This is not a Unity camera or transform.
    /// </summary>
    /// <returns>False for absent capability, a missing/stale handle or an unready viewer.</returns>
    /// <remarks>When supported, requires the existing owner-command read context.</remarks>
    public bool TryGetEffectiveViewPosition(out Vector3 position) =>
        SlForgeGame.TryReadEffectiveViewPosition(Handle, out position);

    /// <summary>Stored role pose; not the camera or a valid world pose for every role.</summary>
    public Vector3 StoredPosition => PlayerStateSnapshot.RoleOf(SlForgeGame.ReadPlayerState(Handle)).StoredPosition;
    public float StoredYaw => SlForgeGame.ReadPlayerState(Handle).Yaw;

    public bool TryGetStoredPosition(out Vector3 position)
    {
        bool ok = SlForgeGame.TryReadPlayerState(Handle, out var state);
        position = ok ? PlayerStateSnapshot.RoleOf(state).StoredPosition : default;
        return ok;
    }

    public bool TryGetView(out PlayerView view) => SlForgeGame.TryPlayerView(Handle, out view);

    public bool TryGetStoredYaw(out float yaw)
    {
        bool ok = SlForgeGame.TryReadPlayerState(Handle, out var state);
        yaw = ok ? state.Yaw : 0;
        return ok;
    }

    /// <summary>Stored position and yaw from a single host read (no torn pose between two calls).</summary>
    public (Vector3 Position, float Yaw) ReadPose()
    {
        var role = PlayerStateSnapshot.RoleOf(SlForgeGame.ReadPlayerState(Handle));
        return (role.StoredPosition, role.StoredYaw);
    }

    public bool TryReadPose(out Vector3 position, out float yaw)
    {
        bool ok = SlForgeGame.TryReadPlayerState(Handle, out var state);
        if (ok)
        {
            var role = PlayerStateSnapshot.RoleOf(state);
            position = role.StoredPosition;
            yaw = role.StoredYaw;
        }
        else
        {
            position = default;
            yaw = 0;
        }
        return ok;
    }

    public bool Equals(Movement other) => Handle == other.Handle;
    public override bool Equals(object? obj) => obj is Movement other && Equals(other);
    public override int GetHashCode() => Handle.GetHashCode();
    public static bool operator ==(Movement left, Movement right) => left.Handle == right.Handle;
    public static bool operator !=(Movement left, Movement right) => left.Handle != right.Handle;

    /// <summary>Current scale (`Vector3.one` unless changed). Throws when the handle is stale.</summary>
    public Vector3 Scale => TryGetScale(out var scale)
        ? scale
        : throw new GameEntityUnavailableException($"Player handle {Handle} is unavailable");
    /// <summary>False for a stale handle (or a non-FPC role; see <see cref="TrySetScale"/>).</summary>
    public bool TryGetScale(out Vector3 scale) => SlForgeGame.TryPlayerScale(Handle, out scale);

    /// <summary>Current gravity (`DefaultGravity` unless changed). Throws when the handle is stale.</summary>
    public Vector3 Gravity => TryGetGravity(out var gravity)
        ? gravity
        : throw new GameEntityUnavailableException($"Player handle {Handle} is unavailable");
    /// <summary>False for a stale handle.</summary>
    public bool TryGetGravity(out Vector3 gravity) => SlForgeGame.TryPlayerGravity(Handle, out gravity);

    /// <summary>Every component must be finite, not zero, and at most 1000 either way; negative ones mirror the player. FPC roles only.</summary>
    public bool TrySetScale(Vector3 scale) => SlForgeGame.PlayerSetScale(Handle, scale);
    public void SetScale(Vector3 scale)
    {
        if (!TrySetScale(scale))
            throw new GameEntityUnavailableException("Player is unavailable or scale was rejected");
    }
    /// <summary>Every component must be finite with |value| &lt;= 100000. A room with a gravity of its
    /// own comes first while the player is in it.</summary>
    public bool TrySetGravity(Vector3 gravity) => SlForgeGame.PlayerSetGravity(Handle, gravity);
    public void SetGravity(Vector3 gravity)
    {
        if (!TrySetGravity(gravity))
            throw new GameEntityUnavailableException("Player is unavailable or gravity was rejected");
    }

    /// <summary>Gravity of the game. Only the vertical part moves players.</summary>
    public static readonly Vector3 DefaultGravity = new(0, -19.6f, 0);
    public const float MaxLaunchSpeed = 100;

    /// <summary>
    /// Throws the player up at this speed in m/s, smoothly, like a jump: a human jumps at 4.9.
    /// With the usual gravity they rise speed² / 39.2 metres, and landing faster than 14.5 m/s hurts.
    /// False for a stale handle, a role that does not walk, or an effect that forbids jumping.
    /// </summary>
    public bool TryLaunch(float speed) => SlForgeGame.LaunchPlayer(Handle, speed);
    public void Launch(float speed)
    {
        if (!TryLaunch(speed))
            throw new GameEntityUnavailableException("Player is unavailable or cannot jump");
    }

    /// <summary>Uses the authoritative Session teleport path. False for stale or unsupported role.</summary>
    public bool TryTeleport(Vector3 position) => SlForgeGame.TryTeleportPlayer(Handle, position);
    public void Teleport(Vector3 position)
    {
        if (!TryTeleport(position))
            throw new GameEntityUnavailableException("Player is unavailable or its role does not support teleport");
    }
}
