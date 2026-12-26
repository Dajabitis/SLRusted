using LabApi.Features.Wrappers;
using MapGeneration.Distributors;
using MapGeneration;
using LockerChamber = LabApi.Features.Wrappers.LockerChamber;
using Locker = LabApi.Features.Wrappers.Locker;

namespace LabApi.Events.Arguments.PlayerEvents
{
    using Interfaces;

    public class PlayerInteractingDoorEventArgs : EventArgs, IAccessEvent
    {
        internal PlayerInteractingDoorEventArgs(Player player, Door door, bool canOpen) => (Player, Door, CanOpen) = (player, door, canOpen);
        public Player Player { get; }
        public Door Door { get; }
        public bool CanOpen { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerInteractingLockerEventArgs : EventArgs, IAccessEvent
    {
        internal PlayerInteractingLockerEventArgs(Player player, Locker locker, LockerChamber chamber, bool canOpen)
        {
            (Player, CanOpen) = (player, canOpen);
            (Locker, Chamber) = (locker, chamber);
        }

        public Player Player { get; }
        public Locker Locker { get; }
        public LockerChamber Chamber { get; }
        public bool CanOpen { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerUnlockingGeneratorEventArgs : EventArgs, IAccessEvent
    {
        internal PlayerUnlockingGeneratorEventArgs(Player player, Generator generator, bool canOpen) => (Player, Generator, CanOpen) = (player, generator, canOpen);
        public Player Player { get; }
        public Generator Generator { get; }
        public bool CanOpen { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerUnlockingWarheadButtonEventArgs : EventArgs, IAccessEvent
    {
        internal PlayerUnlockingWarheadButtonEventArgs(Player player, bool canOpen) => (Player, CanOpen) = (player, canOpen);
        public Player Player { get; }
        public bool CanOpen { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>Refused, the hit of SCP-106 still hurts.</summary>
    public class PlayerEnteringPocketDimensionEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerEnteringPocketDimensionEventArgs(Player player) => Player = player;
        public Player Player { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerEnteredPocketDimensionEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerEnteredPocketDimensionEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }

    public class PlayerLeftPocketDimensionEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerLeftPocketDimensionEventArgs(Player player, bool isSuccessful) =>
            (Player, IsSuccessful) = (player, isSuccessful);
        public Player Player { get; }
        public bool IsSuccessful { get; }
    }

    /// <summary>Asked again on every tick that a refused player stays in range.</summary>
    public class PlayerTriggeringTeslaEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerTriggeringTeslaEventArgs(Player player, Tesla tesla) =>
            (Player, Tesla) = (player, tesla);
        public Player Player { get; }
        public Tesla Tesla { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerTriggeredTeslaEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerTriggeredTeslaEventArgs(Player player, Tesla tesla) =>
            (Player, Tesla) = (player, tesla);
        public Player Player { get; }
        public Tesla Tesla { get; }
    }

    /// <summary>Only when the door moved.</summary>
    public class PlayerInteractedDoorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerInteractedDoorEventArgs(Player player, Door door, bool canOpen) =>
            (Player, Door, CanOpen) = (player, door, canOpen);
        public Player Player { get; }
        public Door Door { get; }
        public bool CanOpen { get; }
    }

    public class PlayerInteractedElevatorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerInteractedElevatorEventArgs(Player player, Elevator elevator) =>
            (Player, Elevator) = (player, elevator);
        public Player Player { get; }
        public Elevator Elevator { get; }
    }

    /// <summary>Only when the chamber moved. The locker is never a <see cref="PedestalLocker"/> here.</summary>
    public class PlayerInteractedLockerEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerInteractedLockerEventArgs(Player player, Locker locker, LockerChamber chamber, bool canOpen) =>
            (Player, Locker, Chamber, CanOpen) = (player, locker, chamber, canOpen);
        public Player Player { get; }
        public Locker Locker { get; }
        public LockerChamber Chamber { get; }
        public bool CanOpen { get; }
    }

    public class PlayerOpenedGeneratorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerOpenedGeneratorEventArgs(Player player, Generator generator) =>
            (Player, Generator) = (player, generator);
        public Player Player { get; }
        public Generator Generator { get; }
    }

    public class PlayerClosedGeneratorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerClosedGeneratorEventArgs(Player player, Generator generator) =>
            (Player, Generator) = (player, generator);
        public Player Player { get; }
        public Generator Generator { get; }
    }

    public class PlayerActivatedGeneratorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerActivatedGeneratorEventArgs(Player player, Generator generator) =>
            (Player, Generator) = (player, generator);
        public Player Player { get; }
        public Generator Generator { get; }
    }

    public class PlayerDeactivatedGeneratorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerDeactivatedGeneratorEventArgs(Player player, Generator generator) =>
            (Player, Generator) = (player, generator);
        public Player Player { get; }
        public Generator Generator { get; }
    }

    public class PlayerUnlockedGeneratorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerUnlockedGeneratorEventArgs(Player player, Generator generator) =>
            (Player, Generator) = (player, generator);
        public Player Player { get; }
        public Generator Generator { get; }
    }

    public class PlayerUnlockedWarheadButtonEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerUnlockedWarheadButtonEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }

    public class PlayerInteractedWarheadLeverEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerInteractedWarheadLeverEventArgs(Player player, bool enabled) =>
            (Player, Enabled) = (player, enabled);
        public Player Player { get; }
        public bool Enabled { get; }
    }

    /// <summary>Looked for ten times a second.</summary>
    public class PlayerRoomChangedEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerRoomChangedEventArgs(Player player, Room? oldRoom, Room? newRoom) =>
            (Player, OldRoom, NewRoom) = (player, oldRoom, newRoom);
        public Player Player { get; }
        public Room? OldRoom { get; }
        public Room? NewRoom { get; }
    }

    /// <summary>Looked for ten times a second.</summary>
    public class PlayerZoneChangedEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerZoneChangedEventArgs(Player player, FacilityZone oldZone, FacilityZone newZone) =>
            (Player, OldZone, NewZone) = (player, oldZone, newZone);
        public Player Player { get; }
        public FacilityZone OldZone { get; }
        public FacilityZone NewZone { get; }
    }

    /// <summary>Only when the elevator would move.</summary>
    public class PlayerInteractingElevatorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerInteractingElevatorEventArgs(Player player, Elevator elevator) =>
            (Player, Elevator) = (player, elevator);
        public Player Player { get; }
        public Elevator Elevator { get; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>Only when something would change. The lock has <c>UnlockingGenerator</c>.</summary>
    public class PlayerInteractingGeneratorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerInteractingGeneratorEventArgs(Player player, Generator generator, GeneratorBase.GeneratorColliderId colliderId) =>
            (Player, Generator, ColliderId) = (player, generator, colliderId);
        public Player Player { get; }
        public Generator Generator { get; }
        public GeneratorBase.GeneratorColliderId ColliderId { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerInteractedGeneratorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerInteractedGeneratorEventArgs(Player player, Generator generator, GeneratorBase.GeneratorColliderId colliderId) =>
            (Player, Generator, ColliderId) = (player, generator, colliderId);
        public Player Player { get; }
        public Generator Generator { get; }
        public GeneratorBase.GeneratorColliderId ColliderId { get; }
    }

    public class PlayerOpeningGeneratorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerOpeningGeneratorEventArgs(Player player, Generator generator) =>
            (Player, Generator) = (player, generator);
        public Player Player { get; }
        public Generator Generator { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerClosingGeneratorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerClosingGeneratorEventArgs(Player player, Generator generator) =>
            (Player, Generator) = (player, generator);
        public Player Player { get; }
        public Generator Generator { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerActivatingGeneratorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerActivatingGeneratorEventArgs(Player player, Generator generator) =>
            (Player, Generator) = (player, generator);
        public Player Player { get; }
        public Generator Generator { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerDeactivatingGeneratorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerDeactivatingGeneratorEventArgs(Player player, Generator generator) =>
            (Player, Generator) = (player, generator);
        public Player Player { get; }
        public Generator Generator { get; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>The lever has two places: setting another one leaves it where it is.</summary>
    public class PlayerInteractingWarheadLeverEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerInteractingWarheadLeverEventArgs(Player player, bool enabled) =>
            (Player, Enabled) = (player, enabled);
        public Player Player { get; }
        public bool Enabled { get; set; }
        public bool IsAllowed { get; set; } = true;
    }
}
