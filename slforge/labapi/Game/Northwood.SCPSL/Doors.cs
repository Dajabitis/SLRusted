using System.Runtime.CompilerServices;
using Interactables.Interobjects.DoorUtils;
using MapGeneration.Distributors;
using Mirror;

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

    /// <summary>A door as it was when a player used it.</summary>
    public class DoorVariant : NetworkBehaviour, IDoorPermissionRequester
    {
        public bool TargetState;
        public DoorPermissionsPolicy RequiredPermissions;

        internal DoorVariant(uint id, DoorPermissionsPolicy policy, bool isOpen) =>
            (netId, RequiredPermissions, TargetState) = (id, policy, isOpen);

        public DoorPermissionsPolicy PermissionsPolicy => RequiredPermissions;
        public string RequesterLogSignature => $"Door_{netId}";

        /// <summary>For players who use the door.</summary>
        [ServerCalls]
        public void ServerInteract(ReferenceHub ply, byte colliderId)
        {
            if (!ServerCall.IsIt())
                throw new NotSupportedException("A plugin opens doors with Door.IsOpened of LabAPI");
        }
    }
}

namespace MapGeneration.Distributors
{
    public class GeneratorBase : NetworkBehaviour, IDoorPermissionRequester
    {
        internal GeneratorBase(uint id, DoorPermissionsPolicy policy) => (netId, PermissionsPolicy) = (id, policy);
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

    public class LockerChamber : UnityEngine.MonoBehaviour, IDoorPermissionRequester
    {
        internal LockerChamber(DoorPermissionsPolicy policy, bool isOpen) => (PermissionsPolicy, IsOpen) = (policy, isOpen);
        public bool IsOpen;
        public DoorPermissionsPolicy PermissionsPolicy { get; }
        public string RequesterLogSignature => "LockerChamber";
    }
}
