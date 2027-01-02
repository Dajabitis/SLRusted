extern alias sdk;
using System.Runtime.CompilerServices;
using InventorySystem.Items;
using InventorySystem.Items.Firearms.Attachments.Components;
using InventorySystem.Items.Pickups;
using Mirror;
using PlayerRoles;
using PlayerRoles.Subroutines;
using UnityEngine;
using SdkWarhead = sdk::SLForge.SDK.World.Warhead;

// The methods in which the game asks LabAPI's plugins, for plugins that patch them instead. They are empty: the server
// calls one before it does what the method stands for, and does not do it when a patch keeps the method from running.
// Only plugins that patch a method cause it to be called; `PatchedMethods` of the bridge says when.

public class AlphaWarheadController : NetworkBehaviour
{
    internal AlphaWarheadController() { }
    private static readonly AlphaWarheadController One = new();

    /// <summary>When it can be started again after a stop, on the clock of <c>NetworkTime.time</c>. Up to date in <see cref="Singleton"/>.</summary>
    public double CooldownEndTime;

    public static AlphaWarheadController Singleton
    {
        get
        {
            if (ServerTurn.IsOpen && SdkWarhead.TryReadPanel(out float cooldown, out _))
                One.CooldownEndTime = cooldown > 0 ? NetworkTime.time + cooldown : 0;
            return One;
        }
    }

    [ServerCalls, MethodImpl(ServerCall.Kept)]
    public void StartDetonation(bool isAutomatic = false, bool suppressSubtitles = false, ReferenceHub? trigger = null) =>
        ServerCall.Here("Warhead.Start of LabAPI");

    [ServerCalls, MethodImpl(ServerCall.Kept)]
    public void CancelDetonation(ReferenceHub? disabler) => ServerCall.Here("Warhead.Stop of LabAPI");
}

public class AlphaWarheadNukesitePanel : NetworkBehaviour
{
    internal AlphaWarheadNukesitePanel() { }
    internal static AlphaWarheadNukesitePanel One { get; } = new();
    [ServerCalls, MethodImpl(ServerCall.Kept)]
    public void ServerInteract(ReferenceHub ply, byte colliderId) => ServerCall.Here();
}

public class CheaterReport : NetworkBehaviour
{
    internal CheaterReport() { }
    /// <summary>What Mirror makes of the game's <c>CmdReport</c>. <c>notifyGm</c> is for a report to Northwood.</summary>
    [ServerCalls, MethodImpl(ServerCall.Kept)]
    protected internal void UserCode_CmdReport__UInt32__String__Byte_005B_005D__Boolean(uint playerNetId, string reason, byte[] signature, bool notifyGm) =>
        ServerCall.Here();
}

namespace PlayerRoles.Subroutines
{
    /// <summary>The abilities themselves are not here.</summary>
    public interface ISubroutinedRole;

    public abstract class SubroutineBase : MonoBehaviour
    {
        private protected SubroutineBase() { }
        public virtual void ServerProcessCmd(NetworkReader reader) { }
    }

    public abstract class StandardSubroutine<T> : SubroutineBase where T : PlayerRoleBase, ISubroutinedRole
    {
        private protected StandardSubroutine(ReferenceHub owner) => (Owner, CastRole) = (owner, (owner.roleManager.CurrentRole as T)!);
        public new ReferenceHub Owner { get; }
        public T CastRole { get; }
    }

    public abstract class KeySubroutine<T> : StandardSubroutine<T> where T : PlayerRoleBase, ISubroutinedRole
    {
        private protected KeySubroutine(ReferenceHub owner) : base(owner) { }
    }
}

namespace PlayerRoles.PlayableScps.Scp049
{
    public class Scp049Role : FpcStandardScp, ISubroutinedRole
    {
        internal Scp049Role(ReferenceHub? hub) : base(RoleTypeId.Scp049, hub) { }
    }

    public class Scp049SenseAbility : KeySubroutine<Scp049Role>
    {
        internal Scp049SenseAbility(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }

    public class Scp049CallAbility : KeySubroutine<Scp049Role>
    {
        internal Scp049CallAbility(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }

    public class Scp049AttackAbility : KeySubroutine<Scp049Role>
    {
        internal Scp049AttackAbility(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }
}

namespace PlayerRoles.PlayableScps.Scp079
{
    public class Scp079Role : PlayerRoleBase, ISubroutinedRole
    {
        internal Scp079Role() : base(RoleTypeId.Scp079) { }
    }

    public abstract class Scp079AbilityBase : StandardSubroutine<Scp079Role>
    {
        private protected Scp079AbilityBase(ReferenceHub owner) : base(owner) { }
    }

    public abstract class Scp079KeyAbilityBase : Scp079AbilityBase
    {
        private protected Scp079KeyAbilityBase(ReferenceHub owner) : base(owner) { }
    }

    public abstract class Scp079DoorAbility : Scp079KeyAbilityBase
    {
        private protected Scp079DoorAbility(ReferenceHub owner) : base(owner) { }
    }

    public class Scp079DoorLockChanger : Scp079DoorAbility
    {
        internal Scp079DoorLockChanger(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public void ServerUnlock() => ServerCall.Here();
    }

    public class Scp079BlackoutZoneAbility : Scp079KeyAbilityBase
    {
        internal Scp079BlackoutZoneAbility(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }

    public class Scp079TeslaAbility : Scp079KeyAbilityBase
    {
        internal Scp079TeslaAbility(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }

    public class Scp079BlackoutRoomAbility : Scp079KeyAbilityBase
    {
        internal Scp079BlackoutRoomAbility(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }

    public class Scp079LockdownRoomAbility : Scp079KeyAbilityBase
    {
        internal Scp079LockdownRoomAbility(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }
}

namespace PlayerRoles.PlayableScps.Scp079.Cameras
{
    public class Scp079CurrentCameraSync : StandardSubroutine<Scp079Role>
    {
        internal Scp079CurrentCameraSync(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }
}

namespace PlayerRoles.PlayableScps.Scp096
{
    public enum Scp096RageState : byte { Docile, Distressed, Enraged, Calming }

    public class Scp096Role : FpcStandardScp, ISubroutinedRole
    {
        internal Scp096Role(ReferenceHub? hub) : base(RoleTypeId.Scp096, hub) { }
    }

    public class Scp096TryNotToCryAbility : KeySubroutine<Scp096Role>
    {
        internal Scp096TryNotToCryAbility(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }

    public class Scp096PrygateAbility : StandardSubroutine<Scp096Role>
    {
        internal Scp096PrygateAbility(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }

    public class Scp096ChargeAbility : KeySubroutine<Scp096Role>
    {
        internal Scp096ChargeAbility(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }

    public class Scp096TargetsTracker : StandardSubroutine<Scp096Role>
    {
        internal Scp096TargetsTracker(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public bool AddTarget(ReferenceHub target, bool isLooking) => ServerCall.Is();
    }
}

namespace PlayerRoles.PlayableScps.Scp106
{
    public class Scp106Role : FpcStandardScp, ISubroutinedRole
    {
        internal Scp106Role(ReferenceHub? hub) : base(RoleTypeId.Scp106, hub) { }
    }

    public abstract class Scp106VigorAbilityBase : KeySubroutine<Scp106Role>
    {
        private protected Scp106VigorAbilityBase(ReferenceHub owner) : base(owner) { }
    }

    public class Scp106StalkAbility : Scp106VigorAbilityBase
    {
        internal Scp106StalkAbility(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        internal void ServerSetStalk(bool stalkActive) => ServerCall.Here();
    }

    public class Scp106HuntersAtlasAbility : Scp106VigorAbilityBase
    {
        internal Scp106HuntersAtlasAbility(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }

    public class Scp106Attack : Scp106VigorAbilityBase
    {
        internal Scp106Attack(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        internal void ServerShoot() => ServerCall.Here();
    }
}

namespace PlayerRoles.PlayableScps.Scp173
{
    public class Scp173Role : FpcStandardScp, ISubroutinedRole
    {
        internal Scp173Role(ReferenceHub? hub) : base(RoleTypeId.Scp173, hub) { }
    }

    public class Scp173TeleportAbility : KeySubroutine<Scp173Role>
    {
        internal Scp173TeleportAbility(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        internal bool TryBlink(float maxDis) => ServerCall.Is();
    }

    public class Scp173TantrumAbility : KeySubroutine<Scp173Role>
    {
        internal Scp173TantrumAbility(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }

    public class Scp173SnapAbility : KeySubroutine<Scp173Role>
    {
        internal Scp173SnapAbility(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }

    public class Scp173BreakneckSpeedsAbility : KeySubroutine<Scp173Role>
    {
        internal Scp173BreakneckSpeedsAbility(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }
}

namespace PlayerRoles.PlayableScps.Scp939
{
    public class Scp939Role : FpcStandardScp, ISubroutinedRole
    {
        internal Scp939Role(ReferenceHub? hub) : base(RoleTypeId.Scp939, hub) { }
    }

    public class Scp939ClawAbility : Subroutines.ScpAttackAbilityBase<Scp939Role>
    {
        internal Scp939ClawAbility(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        protected internal override void DamagePlayer(ReferenceHub hub, float damage) => ServerCall.Here();
    }

    public class Scp939AmnesticCloudAbility : KeySubroutine<Scp939Role>
    {
        internal Scp939AmnesticCloudAbility(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }

    public class Scp939LungeAbility : KeySubroutine<Scp939Role>
    {
        internal Scp939LungeAbility(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }
}

namespace PlayerRoles.PlayableScps.Subroutines
{
    public abstract class ScpAttackAbilityBase<T> : KeySubroutine<T> where T : PlayerRoleBase, ISubroutinedRole
    {
        private protected ScpAttackAbilityBase(ReferenceHub owner) : base(owner) { }
        protected internal virtual void DamagePlayer(ReferenceHub hub, float damage) { }
    }
}

namespace PlayerRoles.PlayableScps.Scp3114
{
    public class Scp3114Role : FpcStandardScp, ISubroutinedRole
    {
        internal Scp3114Role(ReferenceHub? hub) : base(RoleTypeId.Scp3114, hub) { }
    }

    public class Scp3114Reveal : KeySubroutine<Scp3114Role>
    {
        internal Scp3114Reveal(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }

    public class Scp3114Disguise : KeySubroutine<Scp3114Role>
    {
        internal Scp3114Disguise(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }

    public class Scp3114Dance : StandardSubroutine<Scp3114Role>
    {
        internal Scp3114Dance(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }

    public class Scp3114Strangle : KeySubroutine<Scp3114Role>
    {
        internal Scp3114Strangle(ReferenceHub owner) : base(owner) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }
}

namespace PlayerRoles.FirstPersonControl.NetworkMessages
{
    public struct FpcNoclipToggleMessage : NetworkMessage
    {
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public void ProcessMessage(NetworkConnection sender) => ServerCall.Here();
    }
}

namespace PlayerRoles.FirstPersonControl.Spawnpoints
{
    public static class RoleSpawnpointManager
    {
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        internal static void SetPosition(ReferenceHub hub, PlayerRoleBase newRole) => ServerCall.Here();
    }
}

namespace Scp914
{
    public enum Scp914InteractCode : byte { ChangeMode, Activate }

    public class Scp914Controller : NetworkBehaviour
    {
        internal Scp914Controller() { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public void ServerInteract(ReferenceHub ply, byte colliderId) => ServerCall.Here();
    }
}

namespace Interactables.Interobjects
{
    public class Scp330Interobject : NetworkBehaviour
    {
        internal Scp330Interobject() { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public void ServerInteract(ReferenceHub ply, byte colliderId) => ServerCall.Here();
    }
}

namespace Respawning.Waves
{
    public static class WaveSpawner
    {
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public static List<ReferenceHub> SpawnWave(SpawnableWaveBase wave) => ServerCall.Is() ? [] : [];
    }
}

namespace InventorySystem.Disarming
{
    public readonly struct DisarmMessage(ReferenceHub? playerToDisarm, bool disarm) : NetworkMessage
    {
        public readonly ReferenceHub? PlayerToDisarm = playerToDisarm;
        public readonly bool Disarm = disarm;
    }

    public static class DisarmingHandlers
    {
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        internal static void ServerProcessDisarmMessage(NetworkConnection conn, DisarmMessage msg) => ServerCall.Here();
    }
}

namespace InventorySystem.Searching
{
    public abstract class PickupSearchCompletor
    {
        private protected PickupSearchCompletor(ReferenceHub hub, ItemPickupBase pickup) => (Hub, TargetPickup) = (hub, pickup);
        public readonly ItemPickupBase TargetPickup;
        public ReferenceHub Hub { get; }
        public virtual void Complete() { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public virtual bool ValidateStart() => ServerCall.Is();
    }

    internal sealed class AnySearchCompletor(ReferenceHub hub, ItemPickupBase pickup) : PickupSearchCompletor(hub, pickup);

    public class ItemSearchCompletor : PickupSearchCompletor
    {
        internal ItemSearchCompletor(ReferenceHub hub, ItemPickupBase pickup) : base(hub, pickup) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override bool ValidateStart() => ServerCall.Is();
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void Complete() => ServerCall.Here();
    }

    public class AmmoSearchCompletor : PickupSearchCompletor
    {
        internal AmmoSearchCompletor(ReferenceHub hub, ItemPickupBase pickup) : base(hub, pickup) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override bool ValidateStart() => ServerCall.Is();
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void Complete() => ServerCall.Here();
    }

    public class ArmorSearchCompletor : PickupSearchCompletor
    {
        internal ArmorSearchCompletor(ReferenceHub hub, ItemPickupBase pickup) : base(hub, pickup) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override bool ValidateStart() => ServerCall.Is();
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void Complete() => ServerCall.Here();
    }

    public class Scp330SearchCompletor : PickupSearchCompletor
    {
        internal Scp330SearchCompletor(ReferenceHub hub, ItemPickupBase pickup) : base(hub, pickup) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void Complete() => ServerCall.Here();
    }
}

namespace InventorySystem.Items.Firearms.Ammo
{
    public class AmmoPickup : ItemPickupBase { internal AmmoPickup() { } }
}

namespace InventorySystem
{
    public static class InventoryItemProvider
    {
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public static void ServerGrantLoadout(ReferenceHub target, RoleTypeId role, bool resetInventory = true) => ServerCall.Here();
    }

    public static class InventoryExtensions
    {
        /// <summary>A frame late, and without the pickup it came from.</summary>
        public static event Action<ReferenceHub, ItemBase, ItemPickupBase?>? OnItemAdded;
        /// <summary>A frame late, and without the pickup it became.</summary>
        public static event Action<ReferenceHub, ItemBase, ItemPickupBase?>? OnItemRemoved;

        internal static bool IsHeard => OnItemAdded is not null || OnItemRemoved is not null;
        internal static void TellAdded(ReferenceHub hub, ItemBase item) => Tell(OnItemAdded, hub, item);
        internal static void TellRemoved(ReferenceHub hub, ItemBase item) => Tell(OnItemRemoved, hub, item);
        internal static void Forget() => (OnItemAdded, OnItemRemoved) = (null, null);

        private static void Tell(Action<ReferenceHub, ItemBase, ItemPickupBase?>? to, ReferenceHub hub, ItemBase item)
        {
            foreach (var handler in Delegate.EnumerateInvocationList(to))
                try { handler(hub, item, null); }
                catch (Exception e) { UnityEngine.Debug.LogException(e); }
        }

        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public static List<Items.Firearms.Ammo.AmmoPickup> ServerDropAmmo(this Inventory inv, ItemType ammoType, ushort amount, bool checkMinimals = false) => ServerCall.Is("Player.DropAmmo of LabAPI") ? [] : [];
    }
}

namespace InventorySystem.Items.Coin
{
    public class Coin : ItemBase
    {
        internal Coin() { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }
}

namespace InventorySystem.Items.ToggleableLights
{
    public static class FlashlightNetworkHandler
    {
        public readonly struct FlashlightMessage(ushort flashlightSerial, bool newState) : NetworkMessage
        {
            public readonly ushort Serial = flashlightSerial;
            public readonly bool NewState = newState;
        }

        [ServerCalls, MethodImpl(ServerCall.Kept)]
        internal static void ServerProcessMessage(NetworkConnection conn, FlashlightMessage msg) => ServerCall.Here();
    }
}

namespace InventorySystem.Items.Usables
{
    public struct StatusMessage(StatusMessage.StatusType status, ushort serial) : NetworkMessage
    {
        public enum StatusType : byte { Start, Cancel }
        public StatusType Status = status;
        public ushort ItemSerial = serial;
    }

    public static class UsableItemsController
    {
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        internal static void ServerReceivedStatus(NetworkConnection conn, StatusMessage msg) => ServerCall.Here();
    }
}

namespace InventorySystem.Items.Firearms.Attachments
{
    public struct AttachmentsChangeRequest(ushort weapon, uint code) : NetworkMessage
    {
        public ushort WeaponSerial = weapon;
        public uint AttachmentsCode = code;
    }

    public static class AttachmentsServerHandler
    {
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        internal static void ServerReceiveChangeRequest(NetworkConnection conn, AttachmentsChangeRequest msg) => ServerCall.Here();
    }
}

namespace InventorySystem.Items.Firearms.Attachments
{
    public class FlashlightAttachment : Attachment
    {
        internal FlashlightAttachment(Firearm firearm) : base(firearm, AttachmentName.Flashlight, AttachmentSlot.BottomRail, 0) => Firearm = firearm;
        public Firearm Firearm { get; }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }
}

namespace InventorySystem.Items.Firearms.Modules
{
    public class AutomaticActionModule : ModuleBase
    {
        internal AutomaticActionModule(Firearm firearm) : base(firearm) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        internal void UpdateServer() => ServerCall.Here();
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        internal void ServerShoot(ReferenceHub? primaryTarget) => ServerCall.Here();
    }

    public class PumpActionModule : ModuleBase
    {
        internal PumpActionModule(Firearm firearm) : base(firearm) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        internal void UpdateServer() => ServerCall.Here();
    }

    public class CylinderAmmoModule : ModuleBase
    {
        internal CylinderAmmoModule(Firearm firearm) : base(firearm) { }
        public class Chamber { internal Chamber() { } }
    }

    public class DoubleActionModule : ModuleBase
    {
        internal DoubleActionModule(Firearm firearm) : base(firearm) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        internal void FireLive(CylinderAmmoModule.Chamber chamber, NetworkReader extraData) => ServerCall.Here();
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        internal void FireDry() => ServerCall.Here();
    }

    public class DisruptorActionModule : ModuleBase
    {
        internal DisruptorActionModule(Firearm firearm) : base(firearm) { }
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        internal void ServerProcessStartCmd(bool ads) => ServerCall.Here();
    }

    public abstract class AnimatorReloaderModuleBase : ModuleBase
    {
        private protected AnimatorReloaderModuleBase(Firearm firearm) : base(firearm) { }
        /// <summary>Both for a reload and an unload.</summary>
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public override void ServerProcessCmd(NetworkReader reader) => ServerCall.Here();
    }

    internal sealed class ReloaderModule(Firearm firearm) : AnimatorReloaderModuleBase(firearm);
}
