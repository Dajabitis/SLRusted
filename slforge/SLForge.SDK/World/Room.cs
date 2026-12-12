using System.Numerics;

namespace SLForge.SDK;

/// <summary>
/// One facility room in the current map epoch: the world ID plus the round-local room
/// index, with the fields captured when this value was created. Room and zone IDs are
/// the raw 15.0 schema identifiers. Re-read with <see cref="TryRefresh"/> after a round
/// or map change; mutations re-check the world ID on the host.
/// </summary>
public readonly record struct Room(ulong WorldId, uint Index, int RoomNameId, int ZoneId,
    Vector3 Position, bool HasLight)
{
    internal static Room From(RoomStateNativeV1 raw) => new(raw.WorldId, raw.Index, raw.Name, raw.Zone,
        new(raw.PositionX, raw.PositionY, raw.PositionZ), raw.HasLight != 0);

    public bool Exists => TryRefresh(out _);

    public bool TryRefresh(out Room fresh)
    {
        foreach (var candidate in Facility.Rooms)
        {
            if (candidate.WorldId == WorldId && candidate.Index == Index)
            {
                fresh = candidate;
                return true;
            }
        }
        fresh = default;
        return false;
    }

    public Room Refresh() => TryRefresh(out var fresh) ? fresh
        : throw new GameEntityUnavailableException($"Room {Index} of world {WorldId} is unavailable");

    public bool TrySetLightColor(Vector4 color) => SlForgeGame.SetRoomColor(this, color);

    public void SetLightColor(Vector4 color)
    {
        if (!TrySetLightColor(color))
            throw new GameEntityUnavailableException($"Room {Index} of world {WorldId} is unavailable");
    }

    /// <summary>Returns the number of affected room lights; zero is a valid result.</summary>
    public bool TryBlackout(float seconds, out uint lights) => SlForgeGame.Blackout(this, seconds, out lights);

    public uint Blackout(float seconds)
    {
        if (!TryBlackout(seconds, out var lights))
            throw new GameEntityUnavailableException($"Room {Index} of world {WorldId} is unavailable");
        return lights;
    }
}

public static class Facility
{
    public static IReadOnlyList<Room> Rooms => SlForgeGame.ReadRooms();

    public static bool TryGetRoom(Player player, out Room room) => SlForgeGame.TryCurrentRoom(player.Handle, out room);
}
