extern alias sdk;
using System.Runtime.CompilerServices;
using Interactables.Interobjects.DoorUtils;
using Mirror;
using SdkElevator = sdk::SLForge.SDK.World.Elevator;
using SdkGroup = sdk::SLForge.SDK.World.ElevatorGroup;
using SdkState = sdk::SLForge.SDK.World.ElevatorSnapshot;

namespace Interactables
{
    /// <summary>What players use a thing by.</summary>
    public class InteractableCollider : UnityEngine.MonoBehaviour
    {
        internal InteractableCollider() { }
        public UnityEngine.MonoBehaviour? Target;
        public byte ColliderId;
    }
}

namespace Interactables.Interobjects
{
    public enum ElevatorGroup
    {
        GateA01, GateB, LczA01, LczA02, LczB01, LczB02, Nuke01, Scp049, Nuke02, ServerRoom, GateA02, Scp914, LczC01, LczC02,
        SzMiniwaveSpawn01, SzMiniwaveSpawn02, SzMiniwaveSpawn03, SzMiniwaveSpawn04, SzMiniwaveSpawn05, Scp953,
    }

    public abstract class ElevatorChamber : NetworkBehaviour
    {
        public enum ElevatorSequence { StartingSequence, DoorClosing, MovingAway, Arriving, DoorOpening, Ready }

        private static readonly Dictionary<ElevatorGroup, ElevatorChamber> Known = [];

        public ElevatorGroup AssignedGroup;
#pragma warning disable CS0414 // Plugins read them by their names.
        private float _doorOpenTime, _doorCloseTime, _travelTime;
#pragma warning restore CS0414
        private SdkState _known;

        private protected ElevatorChamber() { }

        internal static void ForgetAll() => Known.Clear();

        internal static ElevatorChamber Of(ElevatorGroup group)
        {
            if (!Known.TryGetValue(group, out ElevatorChamber? chamber) || chamber.Destroyed)
                Known[group] = chamber = new UsedElevator { AssignedGroup = group };
            chamber.Read();
            return chamber;
        }

        /// <summary>What was known last while the server cannot be asked.</summary>
        internal SdkState Read()
        {
            if (ServerTurn.IsOpen && SdkElevator.TryRead((SdkGroup)AssignedGroup, out SdkState now))
                (_known, _travelTime, _doorOpenTime, _doorCloseTime) = (now, now.TravelTime, now.DoorOpenTime, now.DoorCloseTime);
            return _known;
        }

        public ElevatorSequence CurSequence => (ElevatorSequence)Read().Sequence;
        public bool IsReady => CurSequence == ElevatorSequence.Ready;
        public int DestinationLevel => Read().DestinationLevel;
        public int NextLevel => Read().NextLevel;
        public DoorLockReason ActiveLocksAnyDoors => (DoorLockReason)Read().LocksOfAny;
        public DoorLockReason ActiveLocksAllDoors => (DoorLockReason)Read().LocksOfAll;

        /// <summary>A busy elevator always goes there afterwards.</summary>
        public void ServerSetDestination(int level, bool allowQueueing)
        {
            ArgumentOutOfRangeException.ThrowIfNegative(level);
            if (IsReady || allowQueueing)
                ServerTurn.Do(() => SdkElevator.TrySend((SdkGroup)AssignedGroup, (uint)level));
        }

        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public void ServerInteract(ReferenceHub ply, byte colliderId) => ServerCall.Here();
    }

    internal sealed class UsedElevator : ElevatorChamber;

    public class ElevatorPanel : InteractableCollider
    {
        internal ElevatorPanel(ElevatorChamber chamber) => (AssignedChamber, Target) = (chamber, chamber);
        public ElevatorChamber AssignedChamber { get; }
    }
}
