using LabApi.Events.Handlers;
using LabApi.Features.Wrappers;
using MapGeneration;
using LabApi.Events.Arguments.PlayerEvents;

namespace SLForge.LabApi;

/// <summary>Tells plugins when a player comes into another room or zone, by looking now and then.</summary>
internal sealed class SeenRooms
{
    private const int FramesBetween = 6;
    private readonly Dictionary<Player, Room?> _rooms = [];
    private int _frames;

    public void Update()
    {
        if (!PlayerEvents.RoomChanged.IsUsed && !PlayerEvents.ZoneChanged.IsUsed)
        {
            _rooms.Clear();
            return;
        }
        if (_frames++ % FramesBetween != 0)
            return;
        foreach (Player gone in _rooms.Keys.Where(player => player.IsDestroyed).ToArray())
            _rooms.Remove(gone);
        foreach (Player player in Player.List)
        {
            Room? now = player.IsHost ? null : player.Room;
            Room? before = _rooms.GetValueOrDefault(player);
            if (now == before)
                continue;
            _rooms[player] = now;
            PlayerEvents.RoomChanged.Invoke(new PlayerRoomChangedEventArgs(player, before, now));
            FacilityZone oldZone = before?.Zone ?? FacilityZone.None, newZone = now?.Zone ?? FacilityZone.None;
            if (oldZone != newZone)
                PlayerEvents.ZoneChanged.Invoke(new PlayerZoneChangedEventArgs(player, oldZone, newZone));
        }
    }
}
