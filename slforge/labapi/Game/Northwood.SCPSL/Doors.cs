extern alias sdk;
using System.Runtime.CompilerServices;
using Interactables.Interobjects.DoorUtils;
using MapGeneration.Distributors;
using Mirror;
using SdkDetails = sdk::SLForge.SDK.World.DoorDetails;
using SdkDoor = sdk::SLForge.SDK.World.Door;
using SdkDoors = sdk::SLForge.SDK.World.Doors;
using SdkKind = sdk::SLForge.SDK.World.DoorKind;
using SdkLockReason = sdk::SLForge.SDK.World.DoorLockReason;

public class AlphaWarheadActivationPanel : NetworkBehaviour, IDoorPermissionRequester
{
    internal AlphaWarheadActivationPanel() { }
    public static AlphaWarheadActivationPanel Instance { get; } = new();
    public DoorPermissionsPolicy PermissionsPolicy => new(DoorPermissionFlags.AlphaWarhead);
    public string RequesterLogSignature => "AlphaWarheadActivationPanel";

    [ServerCalls, MethodImpl(ServerCall.Kept)]
    public void ServerInteract(ReferenceHub ply, byte colliderId) => ServerCall.Here();

    /// <summary>For the cover of the button.</summary>
    [ServerCalls, MethodImpl(ServerCall.Kept)]
    internal void ServerInteractKeycard(ReferenceHub ply) => ServerCall.Here();
}

public static class Escape
{
    public enum EscapeScenarioType { None, ClassD, CuffedClassD, Scientist, CuffedScientist, Custom }

    /// <summary>Only for players in the escape zone.</summary>
    [ServerCalls, MethodImpl(ServerCall.Kept)]
    internal static void ServerHandlePlayer(ReferenceHub hub) => ServerCall.Here();
}

namespace Interactables.Interobjects.DoorUtils
{
    [Flags]
    public enum DoorPermissionFlags : ushort
    {
        None = 0, Checkpoints = 1, ExitGates = 2, Intercom = 4, AlphaWarhead = 8, ContainmentLevelOne = 16,
        ContainmentLevelTwo = 32, ContainmentLevelThree = 64, ArmoryLevelOne = 128, ArmoryLevelTwo = 256,
        ArmoryLevelThree = 512, ScpOverride = 1024, All = 2047,
    }

    [Flags]
    public enum DoorLockReason : ushort
    {
        None = 0, Regular079 = 1, Lockdown079 = 2, Warhead = 4, AdminCommand = 8, DecontLockdown = 16,
        DecontEvacuate = 32, SpecialDoorFeature = 64, NoPower = 128, Isolation = 256, Lockdown2176 = 512,
    }

    public delegate void PermissionUsed(IDoorPermissionRequester requester, bool success);

    public interface IDoorPermissionRequester
    {
        DoorPermissionsPolicy PermissionsPolicy { get; }
        string RequesterLogSignature { get; }
    }

    public interface IDoorPermissionProvider
    {
        PermissionUsed PermissionsUsedCallback { get; }
        DoorPermissionFlags GetPermissions(IDoorPermissionRequester requester);
    }

    public struct DoorPermissionsPolicy(DoorPermissionFlags requiredPermissions, bool requireAll = false, bool bypass2176 = false)
    {
        public DoorPermissionFlags RequiredPermissions = requiredPermissions;
        public bool RequireAll = requireAll;
        public bool Bypass2176 = bypass2176;

        public readonly bool CheckPermissions(DoorPermissionFlags flags) =>
            RequiredPermissions == DoorPermissionFlags.None
            || (RequireAll ? flags.HasFlagAll(RequiredPermissions) : flags.HasFlagAny(RequiredPermissions));

        public readonly bool CheckPermissions(IDoorPermissionProvider provider, IDoorPermissionRequester requester, out PermissionUsed? callback)
        {
            callback = RequiredPermissions == DoorPermissionFlags.None ? null : provider.PermissionsUsedCallback;
            return CheckPermissions(provider.GetPermissions(requester));
        }
    }

    public static class DoorPermissionsPolicyExtensions
    {
        public static bool HasFlagAll(this DoorPermissionFlags perm, DoorPermissionFlags flag) => (perm & flag) == flag;
        public static bool HasFlagAny(this DoorPermissionFlags perm, DoorPermissionFlags flag) => (perm & flag) != 0;

        public static bool CheckPermissions(this IDoorPermissionRequester requester, IDoorPermissionProvider provider, out PermissionUsed? callback) =>
            requester.PermissionsPolicy.CheckPermissions(provider, requester, out callback);
    }

    /// <summary>There is one object for each door. Its fields are brought up to date when it is looked up and by its properties.</summary>
    public class DoorVariant : NetworkBehaviour, IDoorPermissionRequester
    {
        private static readonly Dictionary<uint, DoorVariant> Known = [];

        public bool TargetState;
        public DoorPermissionsPolicy RequiredPermissions;

        internal DoorVariant(uint id) => netId = id;

        internal SdkDoor? Sdk { get; private set; }

        internal static void ForgetAll() => Known.Clear();

        /// <param name="policy">For when the server does not tell.</param>
        /// <param name="isOpen">As <paramref name="policy"/>.</param>
        internal static DoorVariant Of(uint id, DoorPermissionsPolicy policy = default, bool isOpen = false) =>
            Of(id, SdkDoors.List.Where(door => door.NetId == id).Select(door => (SdkDoor?)door).FirstOrDefault(), policy, isOpen);

        internal static DoorVariant Of(SdkDoor door) => Of(door.NetId, door, default, door.TargetOpen);

        private static DoorVariant Of(uint id, SdkDoor? real, DoorPermissionsPolicy policy, bool isOpen)
        {
            SdkDetails details = default;
            bool isRead = ServerTurn.IsOpen && real is { } door && door.TryReadDetails(out details);
            if (!Known.TryGetValue(id, out DoorVariant? known) || known.Destroyed || (real is { } other && known.Sdk != other))
            {
                known = details.Kind switch
                {
                    SdkKind.Basic => new BasicDoor(id),
                    SdkKind.Breakable => new BreakableDoor(id),
                    SdkKind.Pryable => new PryableDoor(id),
                    SdkKind.Checkpoint => new CheckpointDoor(id),
                    SdkKind.Elevator => new ElevatorDoor(id),
                    _ => new DoorVariant(id),
                };
                if (isRead)
                    Known[id] = known;
            }
            known.Sdk = real ?? known.Sdk;
            if (isRead)
                known.Take(real!.Value, details);
            else
                (known.RequiredPermissions, known.TargetState) = (policy, isOpen);
            return known;
        }

        private bool Read(out SdkDetails details)
        {
            details = default;
            if (!ServerTurn.IsOpen || Sdk is not { } door || !door.TryRefresh(out SdkDoor now) || !now.TryReadDetails(out details))
                return false;
            Take(now, details);
            return true;
        }

        private protected virtual void Take(SdkDoor door, SdkDetails details)
        {
            (Sdk, TargetState) = (door, door.TargetOpen);
            RequiredPermissions = new((DoorPermissionFlags)details.Permissions, details.RequiresAll);
        }

        public DoorPermissionsPolicy PermissionsPolicy => RequiredPermissions;
        public string RequesterLogSignature => $"Door_{netId}";
        public bool IsMoving => Read(out SdkDetails now) && now.IsMoving;

        public bool NetworkTargetState
        {
            get
            {
                Read(out _);
                return TargetState;
            }
            set
            {
                TargetState = value;
                ServerTurn.Do(() => Sdk?.TrySetOpen(value));
            }
        }

        /// <summary>Setting it changes only the locks that plugins may use, so 0 takes those away and leaves the server's own.</summary>
        public ushort NetworkActiveLocks
        {
            get
            {
                Read(out _);
                return (ushort)(Sdk?.Locks ?? 0);
            }
            set
            {
                foreach (DoorLockReason reason in ForPlugins)
                    ServerChangeLock(reason, ((DoorLockReason)value).HasFlag(reason));
            }
        }

        private static readonly DoorLockReason[] ForPlugins = [DoorLockReason.AdminCommand, DoorLockReason.Isolation];

        /// <summary>Only <see cref="DoorLockReason.AdminCommand"/> and <see cref="DoorLockReason.Isolation"/>: the other locks are the server's own.</summary>
        public void ServerChangeLock(DoorLockReason reason, bool newState)
        {
            if (!ForPlugins.Contains(reason))
                throw new NotSupportedException($"A plugin cannot lock doors as {reason}, only as {string.Join(" or ", ForPlugins)}");
            ServerTurn.Do(() => Sdk?.TrySetLock((SdkLockReason)reason, newState));
        }

        /// <summary>The sound and the lights of a card that does not fit.</summary>
        public void PermissionsDenied(ReferenceHub? ply, byte colliderId) => ServerTurn.Do(() => Sdk?.TryPlayDenied());

        /// <summary>For players who use the door.</summary>
        [ServerCalls]
        public void ServerInteract(ReferenceHub ply, byte colliderId)
        {
            if (!ServerCall.IsIt())
                throw new NotSupportedException("A plugin opens doors with Door.IsOpened of LabAPI");
        }
    }

    public enum DoorAction { Opened, Closed, AccessDenied, Locked, Unlocked, Destroyed }

    public static class DoorEvents
    {
        /// <summary>Only what plugins tell each other: the server does not raise it.</summary>
        public static event Action<DoorVariant, DoorAction, ReferenceHub?>? OnDoorAction;
        internal static void Forget() => OnDoorAction = null;
        public static void TriggerAction(DoorVariant variant, DoorAction action, ReferenceHub? user) => OnDoorAction?.Invoke(variant, action, user);
    }
}

namespace Interactables.Interobjects.DoorButtons
{
    public abstract class ButtonVariant : InteractableCollider
    {
        private protected ButtonVariant(DoorVariant door) => Target = door;
    }

    public abstract class BasicDoorButton : ButtonVariant { private protected BasicDoorButton(DoorVariant door) : base(door) { } }

    internal sealed class HitDoorButton(DoorVariant door) : BasicDoorButton(door);
}

namespace Interactables.Interobjects
{
    public class BasicDoor : DoorVariant
    {
#pragma warning disable CS0414 // Plugins read it by its name.
        private float _remainingAnimCooldown;
#pragma warning restore CS0414
        internal BasicDoor(uint id) : base(id) { }

        private protected override void Take(SdkDoor door, SdkDetails details)
        {
            base.Take(door, details);
            _remainingAnimCooldown = details.AnimationCooldown;
        }
    }

    public class BreakableDoor : BasicDoor { internal BreakableDoor(uint id) : base(id) { } }

    public class PryableDoor : BasicDoor
    {
        internal PryableDoor(uint id) : base(id) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public bool TryPryGate(ReferenceHub player) => ServerCall.Is();
    }

    public class ElevatorDoor : BasicDoor
    {
        internal ElevatorDoor(uint id) : base(id) { }
        public static List<ElevatorDoor> GetDoorsForGroup(ElevatorGroup group) =>
            [.. ElevatorChamber.Of(group).Read().Doors?.Select(id => Of(id)).OfType<ElevatorDoor>() ?? []];
    }

    public class CheckpointDoor : DoorVariant
    {
        internal CheckpointDoor(uint id) : base(id) { }
        public CheckpointSequenceController SequenceCtrl { get; } = new();

        private protected override void Take(SdkDoor door, SdkDetails details)
        {
            base.Take(door, details);
            (SequenceCtrl.OpenLoopTime, SequenceCtrl.WarningTime) = (details.OpenLoopTime, details.WarningTime);
        }
    }

    /// <summary>How long a checkpoint stays open. Plugins cannot change it yet.</summary>
    public class CheckpointSequenceController
    {
        internal CheckpointSequenceController() { }
        public float OpenLoopTime { get; internal set; }
        public float WarningTime { get; internal set; }
    }
}

namespace MapGeneration.Distributors
{
    public class Scp079Generator : GeneratorBase
    {
        internal Scp079Generator(uint id, DoorPermissionsPolicy policy) : base(id, policy) { }
    }

    /// <summary>LabAPI's <c>Generator</c> can also change it.</summary>
    public abstract class GeneratorBase : SpawnableStructure, IDoorPermissionRequester
    {
        private protected GeneratorBase(uint id, DoorPermissionsPolicy policy) => (netId, PermissionsPolicy) = (id, policy);

        private GeneratorState State => GeneratorState.All.Now.Find(state => state.Id == netId) ?? new();
        public bool IsOpen => State.Open;
        public bool IsUnlocked => State.Unlocked;
        public bool Activating => State.Activating;
        public bool Engaged => State.Engaged;
        public short RemainingTime => (short)State.Remaining;
        public float TotalActivationTime => State.ActivationTime;
        public float TotalDeactivationTime => State.DeactivationTime;

        public DoorPermissionsPolicy PermissionsPolicy { get; }
        public string RequesterLogSignature => $"Generator_{netId}";

        public enum GeneratorColliderId : byte { Door, Switch }

        /// <summary>For players who use the generator.</summary>
        [ServerCalls]
        public virtual void ServerInteract(ReferenceHub ply, byte colliderId)
        {
            if (!ServerCall.IsIt())
                throw new NotSupportedException("Plugins cannot use generators yet");
        }
    }
}
