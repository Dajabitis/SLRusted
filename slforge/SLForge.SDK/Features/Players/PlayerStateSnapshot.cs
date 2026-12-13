using System.Numerics;

namespace SLForge.SDK.Features.Players;

/// <summary>Values captured within an owner command; no borrowed game pointers or Unity objects.</summary>
public readonly record struct PlayerStateSnapshot(PlayerIdentity Identity, RoleSnapshot Role,
    float? Health, float? MaxHealth, ushort? CurrentItemSerial, ulong Incarnation)
{
    internal static RoleSnapshot RoleOf(PlayerStateNative value) => new(
        (RoleTypeId)value.RoleId, (TeamId)value.TeamId, value.Alive != 0,
        new Vector3(value.X, value.Y, value.Z), value.Yaw);

    internal static PlayerStateSnapshot From(PlayerIdentity identity, PlayerStateNative value) => new(
        identity, RoleOf(value), value.HasHealth == 0 ? null : value.Health,
        value.HasHealth == 0 ? null : value.MaxHealth,
        value.CurrentSerial == 0 ? null : (ushort)value.CurrentSerial,
        value.Incarnation);
}
