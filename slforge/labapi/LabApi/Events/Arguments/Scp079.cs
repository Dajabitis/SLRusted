using LabApi.Features.Wrappers;
using MapGeneration;
using Camera = LabApi.Features.Wrappers.Camera;

namespace LabApi.Events.Arguments.Scp079Events
{
    using Interfaces;

    public class Scp079ChangingCameraEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp079ChangingCameraEventArgs(Player player, Camera camera) =>
            (Player, Camera) = (player, camera);
        public Player Player { get; }
        public Camera Camera { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp079ChangedCameraEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp079ChangedCameraEventArgs(Player player, Camera camera) =>
            (Player, Camera) = (player, camera);
        public Player Player { get; }
        public Camera Camera { get; }
    }

    public class Scp079BlackingOutRoomEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp079BlackingOutRoomEventArgs(Player player, Room? room) =>
            (Player, Room) = (player, room);
        public Player Player { get; }
        public Room? Room { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp079BlackedOutRoomEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp079BlackedOutRoomEventArgs(Player player, Room? room) =>
            (Player, Room) = (player, room);
        public Player Player { get; }
        public Room? Room { get; }
    }

    public class Scp079BlackingOutZoneEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp079BlackingOutZoneEventArgs(Player player, FacilityZone zone) =>
            (Player, Zone) = (player, zone);
        public Player Player { get; }
        public FacilityZone Zone { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp079BlackedOutZoneEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp079BlackedOutZoneEventArgs(Player player, FacilityZone zone) =>
            (Player, Zone) = (player, zone);
        public Player Player { get; }
        public FacilityZone Zone { get; }
    }

    public class Scp079LockingDownRoomEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp079LockingDownRoomEventArgs(Player player, Room? room) =>
            (Player, Room) = (player, room);
        public Player Player { get; }
        public Room? Room { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp079LockedDownRoomEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp079LockedDownRoomEventArgs(Player player, Room? room) =>
            (Player, Room) = (player, room);
        public Player Player { get; }
        public Room? Room { get; }
    }

    public class Scp079LockingDoorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp079LockingDoorEventArgs(Player player, Door door) =>
            (Player, Door) = (player, door);
        public Player Player { get; }
        public Door Door { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp079LockedDoorEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp079LockedDoorEventArgs(Player player, Door door) =>
            (Player, Door) = (player, door);
        public Player Player { get; }
        public Door Door { get; }
    }

    public class Scp079UnlockingDoorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp079UnlockingDoorEventArgs(Player player, Door door) =>
            (Player, Door) = (player, door);
        public Player Player { get; }
        public Door Door { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp079UnlockedDoorEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp079UnlockedDoorEventArgs(Player player, Door door) =>
            (Player, Door) = (player, door);
        public Player Player { get; }
        public Door Door { get; }
    }

    public class Scp079UsingTeslaEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp079UsingTeslaEventArgs(Player player, Tesla tesla) =>
            (Player, Tesla) = (player, tesla);
        public Player Player { get; }
        public Tesla Tesla { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp079UsedTeslaEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp079UsedTeslaEventArgs(Player player, Tesla tesla) =>
            (Player, Tesla) = (player, tesla);
        public Player Player { get; }
        public Tesla Tesla { get; }
    }
}
