extern alias sdk;
using Interactables.Interobjects.DoorUtils;
using UnityEngine;
using SdkDoor = sdk::SLForge.SDK.World.Door;
using BaseBreakable = Interactables.Interobjects.BreakableDoor;
using BaseCheckpoint = Interactables.Interobjects.CheckpointDoor;
using BaseElevator = Interactables.Interobjects.ElevatorDoor;
using BasePryable = Interactables.Interobjects.PryableDoor;
using SdkDoors = sdk::SLForge.SDK.World.Doors;

namespace LabApi.Features.Enums
{
    public enum DoorName
    {
        None, LczPc, LczWc, LczCheckpointA, LczCheckpointB, LczArmory, Lcz173Bottom, Lcz173Gate, Lcz173Connector,
        Lcz173Armory, LczGr18Inner, LczGr18Gate, Lcz914Gate, Lcz330, Lcz330Chamber, Hcz079FirstGate, Hcz079SecondGate,
        Hcz079Armory, Hcz096, Hcz939Cryo, HczArmory, Hcz049Armory, HczHidChamber, HczHidUpper, HczHidLower,
        HczNukeArmory, Hcz106Primiary, Hcz106Secondary, HczCheckpoint, Hcz127Lab, EzIntercom, EzGateA, EzGateB,
        SurfaceGate, SurfaceNuke, SurfaceEscapePrimary, SurfaceEscapeSecondary, SurfaceEscapeFinal,
    }
}

namespace LabApi.Features.Wrappers
{
    using Enums;

    public class Door
    {
        private SdkDoor? _door => Base.Sdk;

        internal Door(DoorVariant door)
        {
            Base = door;
            Base.Real ??= new FixedPlace(door.netId, "Door", Position, Rotation, () => IsThere(door.netId));
        }

        internal static Door Of(SdkDoor door) => Of(DoorVariant.Of(door));

        internal static Door Of(DoorVariant door) => door switch
        {
            BaseBreakable => new BreakableDoor(door),
            BasePryable => new Gate(door),
            BaseCheckpoint => new CheckpointDoor(door),
            BaseElevator => new ElevatorDoor(door),
            _ => new Door(door),
        };

        /// <summary>Asked about every door that has an object, in every frame.</summary>
        private static bool IsThere(uint netId)
        {
            const int Frames = 50;
            if (ServerTurn.IsOpen && (_there is null || ServerTurn.Frame - _thereAt is >= Frames or < 0))
                (_there, _thereAt) = ([.. SdkDoors.List.Select(door => door.NetId)], ServerTurn.Frame);
            return _there?.Contains(netId) != false;
        }

        private static HashSet<uint>? _there;
        private static int _thereAt;

        public static Door? Get(DoorVariant? doorVariant) => doorVariant is null ? null : Of(doorVariant);

        public Quaternion Rotation => _door is { } door && door.TryGetForward(out var ahead)
            ? Quaternion.LookRotation(new(ahead.X, ahead.Y, ahead.Z)) : Quaternion.identity;
        public GameObject GameObject => Base.gameObject;
        public Transform Transform => Base.transform;

        public static IReadOnlyCollection<Door> List => [.. SdkDoors.List.Select(Of)];

        public static Door? Get(string nametag)
        {
            foreach (SdkDoor door in SdkDoors.List)
                if (door.TryGetName(out string name) && string.Equals(name, nametag, StringComparison.OrdinalIgnoreCase))
                    return Of(door);
            return null;
        }

        public static Door? Get(DoorName doorName) => Get(doorName switch
        {
            DoorName.EzGateA => "GATE_A",
            DoorName.EzGateB => "GATE_B",
            DoorName.SurfaceEscapePrimary => "ESCAPE_PRIMARY",
            DoorName.SurfaceEscapeSecondary => "ESCAPE_SECONDARY",
            DoorName.SurfaceEscapeFinal => "ESCAPE_FINAL",
            _ => throw new NotSupportedException($"The door {doorName} can only be found by its name tag"),
        });

        public DoorVariant Base { get; }
        public DoorPermissionFlags Permissions => Base.RequiredPermissions.RequiredPermissions;
        public Vector3 Position => _door is { } door ? new(door.Position.X, door.Position.Y, door.Position.Z) : default;
        public bool IsDestroyed => Now is null;
        public bool IsLocked => LockReason != DoorLockReason.None;
        /// <summary>As of when it was taken from the list. Asking about each door anew takes long.</summary>
        internal DoorLockReason ListedLocks => (DoorLockReason)(_door?.Locks ?? 0);
        public DoorLockReason LockReason => Now is { } door ? (DoorLockReason)door.Locks : DoorLockReason.None;

        public bool IsOpened
        {
            get => Now is { } door ? door.TargetOpen : Base.TargetState;
            set => _door?.TrySetOpen(value);
        }

        /// <summary>Only <see cref="DoorLockReason.AdminCommand"/> and <see cref="DoorLockReason.Isolation"/>: the other locks are the server's own.</summary>
        public void Lock(DoorLockReason reason, bool enabled) => Base.ServerChangeLock(reason, enabled);

        public static IEnumerable<Door> Get(MapGeneration.FacilityZone facilityZone) => List.Where(door => door.Zone == facilityZone);

        /// <summary>The words on it, empty for most.</summary>
        public string NameTag => _door is { } door && door.TryGetName(out string name) ? name : string.Empty;
        /// <summary>One room, or the two it stands between.</summary>
        public Room[] Rooms => [.. DoorPlace.RoomsOf(Base.netId).Select(Room.At).OfType<Room>()];
        public MapGeneration.FacilityZone Zone => Rooms.FirstOrDefault()?.Zone ?? MapGeneration.FacilityZone.Other;
        public bool CanInteract => !Base.IsMoving;
        public void PlayLockBypassDeniedSound() => ServerTurn.Do(() => _door?.TryPlayDenied());
        public void PlayPermissionDeniedAnimation() => ServerTurn.Do(() => _door?.TryPlayDenied((ushort)Permissions));
        public override string ToString() => $"[{GetType().Name}: NameTag={NameTag}, Zone={Zone}, IsOpened={IsOpened}]";

        private protected bool TryRepairNow()
        {
            bool isDone = false;
            ServerTurn.Do(() => isDone = _door?.TryRepair() == true);
            return isDone;
        }

        private SdkDoor? Now => _door is { } door && door.TryRefresh(out SdkDoor now) ? now : null;

        public override bool Equals(object? obj) => obj is Door other && other.Base.netId == Base.netId;
        public override int GetHashCode() => Base.netId.GetHashCode();
    }

    /// <summary>One that SCP-096 can pry open.</summary>
    public class Gate : Door { internal Gate(DoorVariant door) : base(door) { } }

    /// <summary>One that breaks.</summary>
    public class BreakableDoor : Door
    {
        internal BreakableDoor(DoorVariant door) : base(door) { }
        /// <summary>False when it has to wait for the server.</summary>
        public bool TryRepair() => TryRepairNow();
    }

    public class CheckpointDoor : Door { internal CheckpointDoor(DoorVariant door) : base(door) { } }

    public class ElevatorDoor : Door
    {
        internal ElevatorDoor(DoorVariant door) : base(door) { }
        public Elevator? Elevator => Elevator.List.FirstOrDefault(elevator => elevator.Base.Read().Doors?.Contains(Base.netId) == true);
        public Interactables.Interobjects.ElevatorGroup Group => Elevator?.Group ?? default;
    }
}
