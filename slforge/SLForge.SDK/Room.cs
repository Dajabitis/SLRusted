using System.Numerics;

namespace SLForge.SDK;

/// <summary>Room indices are round-local. WorldId is rechecked by any mutation.</summary>
public readonly record struct RoomSnapshot(ulong WorldId, uint Index, int RoomNameId, int ZoneId,
    Vector3 Position, bool HasLight)
{
    internal static RoomSnapshot From(RoomStateNativeV1 raw) => new(raw.WorldId, raw.Index, raw.Name, raw.Zone,
        new(raw.PositionX, raw.PositionY, raw.PositionZ), raw.HasLight != 0);
}

public static class Facility
{
    public static IReadOnlyList<RoomSnapshot> Rooms => SlForgeGame.ReadRooms();
    public static bool TrySetLightColor(RoomSnapshot room,Vector4 color) => SlForgeGame.SetRoomColor(room,color);
    /// <summary>Returns the number of affected room lights; zero is a valid result.</summary>
    public static bool TryBlackout(RoomSnapshot room, float seconds, out uint lights) => SlForgeGame.Blackout(room, seconds, out lights);
    public static bool TryGetRoom(Player player, out RoomSnapshot room) => SlForgeGame.TryCurrentRoom(player.Handle, out room);
}
