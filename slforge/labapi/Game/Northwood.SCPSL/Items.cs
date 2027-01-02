extern alias sdk;
using System.Runtime.CompilerServices;
using Interactables.Interobjects.DoorUtils;
using InventorySystem.Items;
using UnityEngine;
using SdkDecisions = sdk::SLForge.SDK.World.Decisions;
using SdkJailbird = sdk::SLForge.SDK.Features.Items.JailbirdDetails;
using SdkPlayer = sdk::SLForge.SDK.Features.Players.Player;
using SdkRadio = sdk::SLForge.SDK.Features.Items.RadioDetails;

namespace InventorySystem.Items
{
    public enum ItemType
    {
        None = -1, KeycardJanitor, KeycardScientist, KeycardResearchCoordinator, KeycardZoneManager,
        KeycardGuard, KeycardMTFPrivate, KeycardContainmentEngineer, KeycardMTFOperative, KeycardMTFCaptain,
        KeycardFacilityManager, KeycardChaosInsurgency, KeycardO5, Radio, GunCOM15, Medkit, Flashlight,
        MicroHID, SCP500, SCP207, Ammo12gauge, GunE11SR, GunCrossvec, Ammo556x45, GunFSP9, GunLogicer,
        GrenadeHE, GrenadeFlash, Ammo44cal, Ammo762x39, Ammo9x19, GunCOM18, SCP018, SCP268, Adrenaline,
        Painkillers, Coin, ArmorLight, ArmorCombat, ArmorHeavy, GunRevolver, GunAK, GunShotgun, SCP330,
        SCP2176, SCP244a, SCP244b, SCP1853, ParticleDisruptor, GunCom45, SCP1576, Jailbird, AntiSCP207,
        GunFRMG0, GunA7, Lantern, SCP1344, Snowball, Coal, SpecialCoal, SCP1507Tape, DebugRagdollMover,
        SurfaceAccessPass, GunSCP127, KeycardCustomTaskForce, KeycardCustomSite02, KeycardCustomManagement,
        KeycardCustomMetalCase, MarshmallowItem, SCP1509, Scp021J,
    }

    public enum ItemCategory : byte { None, Keycard, Medical, Radio, Firearm, Grenade, SCPItem, SpecialWeapon, Ammo, Armor }

    internal static class ItemTypes
    {
        /// <summary>As the game's items have it. SCP-127 and the disruptor count as special weapons.</summary>
        public static ItemCategory CategoryOf(this ItemType type) => type switch
        {
            >= ItemType.KeycardJanitor and <= ItemType.KeycardO5 or ItemType.SurfaceAccessPass
                or >= ItemType.KeycardCustomTaskForce and <= ItemType.KeycardCustomMetalCase => ItemCategory.Keycard,
            ItemType.Radio => ItemCategory.Radio,
            ItemType.Medkit or ItemType.Adrenaline or ItemType.Painkillers => ItemCategory.Medical,
            ItemType.MicroHID or ItemType.ParticleDisruptor or ItemType.Jailbird or ItemType.GunSCP127 => ItemCategory.SpecialWeapon,
            ItemType.GunCOM15 or ItemType.GunCOM18 or ItemType.GunCom45 or ItemType.GunE11SR or ItemType.GunCrossvec
                or ItemType.GunFSP9 or ItemType.GunLogicer or ItemType.GunRevolver or ItemType.GunAK or ItemType.GunShotgun
                or ItemType.GunFRMG0 or ItemType.GunA7 => ItemCategory.Firearm,
            ItemType.GrenadeHE or ItemType.GrenadeFlash or ItemType.Coal or ItemType.SpecialCoal => ItemCategory.Grenade,
            ItemType.Ammo12gauge or ItemType.Ammo556x45 or ItemType.Ammo44cal or ItemType.Ammo762x39 or ItemType.Ammo9x19 => ItemCategory.Ammo,
            ItemType.ArmorLight or ItemType.ArmorCombat or ItemType.ArmorHeavy => ItemCategory.Armor,
            ItemType.SCP500 or ItemType.SCP207 or ItemType.AntiSCP207 or ItemType.SCP018 or ItemType.SCP268 or ItemType.SCP330
                or ItemType.SCP2176 or ItemType.SCP244a or ItemType.SCP244b or ItemType.SCP1853 or ItemType.SCP1576
                or ItemType.SCP1344 or ItemType.SCP1509 or ItemType.Scp021J => ItemCategory.SCPItem,
            _ => ItemCategory.None,
        };

        public static bool IsFirearm(this ItemType type) =>
            type is ItemType.GunSCP127 or ItemType.ParticleDisruptor || type.CategoryOf() == ItemCategory.Firearm;
    }

    public enum ItemAddReason { Undefined, PickedUp, AdminCommand, StartingItem, Scp914Upgrade, StatusEffect, Scp2536 }

    /// <summary>An item in a player's inventory. It only names the item; it has none of the game's modules.</summary>
    public abstract class ItemBase : MonoBehaviour
    {
        public ItemType ItemTypeId;
        public ItemCategory Category;
        public ushort ItemSerial { get; internal set; }
        public Identifiers.ItemIdentifier ItemId => new(ItemTypeId, ItemSerial);
        internal SdkPlayer Holder { get; private set; }
        /// <summary>Null for one who has left.</summary>
        public new ReferenceHub? Owner => ReferenceHub.Everyone().FirstOrDefault(hub => hub.netId == Holder.NetId);

        /// <summary>The same item for the game's code, which knows more kinds than are of use to plugins.</summary>
        internal T As<T>(T item) where T : ItemBase
        {
            (item.Holder, item.ItemTypeId, item.Category, item.ItemSerial) = (Holder, ItemTypeId, Category, ItemSerial);
            return item;
        }

        internal static ItemBase Of(SdkPlayer holder, ItemType type, ushort serial)
        {
            ushort permissions = 0;
            bool isSingleUse = false;
            bool known = ServerTurn.IsOpen && SdkDecisions.TryGetItemAccess(holder, serial, false, out permissions, out isSingleUse);
            ItemBase item = type == ItemType.SCP1344 ? new Usables.Scp1344.Scp1344Item()
                : type == ItemType.Jailbird ? new Jailbird.JailbirdItem()
                : type == ItemType.Radio ? new Radio.RadioItem()
                : type.IsFirearm() ? new Firearms.Firearm()
                : !known || (permissions == 0 && !isSingleUse) ? new PlainItem()
                : isSingleUse ? new Keycards.SingleUseKeycardItem() : new Keycards.KeycardItem();
            (item.Holder, item.ItemTypeId, item.Category, item.ItemSerial) = (holder, type, type.CategoryOf(), serial);
            return item;
        }
    }

    internal sealed class PlainItem : ItemBase;
}

namespace InventorySystem.Items.Jailbird
{
    public class JailbirdItem : ItemBase
    {
        internal JailbirdItem() { }

        private SdkJailbird _known;

        public int TotalChargesPerformed { get => Read().Charges; internal set => _known = _known with { Charges = value }; }
        internal JailbirdWearState Wear => (JailbirdWearState)Read().Wear;
        public bool MovementOverrideActive => Read().IsCharging;
        public void ServerReset() => ServerTurn.Do(() => Holder.Inventory.TrySetEnergy(ItemSerial, 1));

        private SdkJailbird Read()
        {
            if (ServerTurn.IsOpen && Holder.Exists && Holder.Inventory.TryReadJailbird(ItemSerial, out SdkJailbird now))
                _known = now;
            return _known;
        }
    }

    public enum JailbirdWearState { Healthy, LowWear, MediumWear, HighWear, AlmostBroken, Broken }

    public class JailbirdPickup : Pickups.ItemPickupBase
    {
        internal JailbirdPickup() { }
        public int TotalCharges { get; internal set; }
    }
}

namespace InventorySystem.Items.Radio
{
    public static class RadioMessages
    {
        public enum RadioRangeLevel : sbyte { RadioDisabled = -1, Short, Long }
        public enum RadioCommand : byte { Enable, Disable, ChangeRange }
    }

    public class RadioItem : ItemBase
    {
        private SdkRadio _known;

        internal RadioItem() { }

        public bool IsUsable => Read() is { IsOn: true, Battery: > 0 };
        public RadioMessages.RadioRangeLevel RangeLevel =>
            Read().IsOn ? (RadioMessages.RadioRangeLevel)_known.Range : RadioMessages.RadioRangeLevel.RadioDisabled;

        /// <summary>From 0 to 100.</summary>
        public byte BatteryPercent
        {
            get => (byte)Math.Round(Read().Battery * 100);
            set => ServerTurn.Do(() => Holder.Inventory.TrySetEnergy(ItemSerial, value / 100f));
        }

        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public void ServerProcessCmd(RadioMessages.RadioCommand command) => ServerCall.Here();

        private SdkRadio Read()
        {
            if (ServerTurn.IsOpen && Holder.Exists && Holder.Inventory.TryReadRadio(ItemSerial, out SdkRadio now))
                _known = now;
            return _known;
        }
    }
}

namespace InventorySystem.Items.Keycards
{
    /// <summary>Any item that opens doors.</summary>
    public class KeycardItem : ItemBase, IDoorPermissionProvider
    {
        internal KeycardItem() { }

        public PermissionUsed PermissionsUsedCallback { get; } = (_, _) => { };

        public virtual DoorPermissionFlags GetPermissions(IDoorPermissionRequester requester)
        {
            bool isOpen = requester is DoorVariant { TargetState: true };
            return SdkDecisions.TryGetItemAccess(Holder, ItemSerial, isOpen, out ushort permissions, out _)
                ? (DoorPermissionFlags)permissions
                : DoorPermissionFlags.None;
        }
    }

    public class SingleUseKeycardItem : KeycardItem
    {
        /// <summary>Those that plugins have been given since the last <see cref="SpendUsed"/>.</summary>
        private static readonly List<SingleUseKeycardItem> Given = [];

#pragma warning disable CS0649 // Plugins set it by its name.
        private bool _destroyed;
#pragma warning restore CS0649

        internal SingleUseKeycardItem() => Given.Add(this);

        public override DoorPermissionFlags GetPermissions(IDoorPermissionRequester requester) =>
            _destroyed ? DoorPermissionFlags.None : base.GetPermissions(requester);

        /// <summary>Uses up the cards that a plugin has marked as destroyed.</summary>
        internal static void SpendUsed()
        {
            foreach (SingleUseKeycardItem card in Given)
                if (card._destroyed)
                    SdkDecisions.TrySpendItem(card.Holder, card.ItemSerial);
            Given.Clear();
        }
    }
}

namespace InventorySystem.Items.Usables.Scp244
{
    public enum Scp244State : byte { Idle, Active, Destroyed, PickedUp }
}

namespace InventorySystem.Items.Usables.Scp330
{
    public enum CandyKindID : byte { None, Rainbow, Yellow, Purple, Red, Green, Blue, Pink, Orange, White, Gray, Black, Brown, Evil }
}

namespace InventorySystem.Items.Usables.Scp1344
{
    public enum Scp1344Status : byte { Idle, Equipping, Activating, Stabbing, Active, Dropping, Deactivating, CancelingDeactivation, Inspecting }

    /// <summary>The goggles. The server runs their states itself; a plugin can only switch the vision on.</summary>
    public class Scp1344Item : ItemBase
    {
        internal Scp1344Item() { }

        public Scp1344Status Status
        {
            set
            {
                if (value != Scp1344Status.Active)
                    throw new NotSupportedException($"SCP-1344 cannot be set to {value} by a plugin");
                Holder.Effects.TrySetIntensity(nameof(CustomPlayerEffects.Scp1344), 1);
            }
        }
    }
}

namespace InventorySystem
{
    /// <summary>What a player carries, as of the last frame.</summary>
    public class InventoryInfo
    {
        /// <summary>Changing it changes nothing.</summary>
        public Dictionary<ushort, ItemBase> Items = [];
        /// <summary>The server gets what is changed here with <see cref="Inventory.SendAmmoNextFrame"/>. It refuses more than one can carry.</summary>
        public Dictionary<ItemType, ushort> ReserveAmmo = [];
    }

    public class Inventory : Mirror.NetworkBehaviour
    {
        internal Inventory() { }

        /// <summary>A loaded plugin reads the items, which are fields and so have to be kept up to date.</summary>
        internal static bool IsRead { get; set; }

        public InventoryInfo UserInventory = new();
        public bool SendAmmoNextFrame;
        /// <summary>What <see cref="InventoryExtensions"/> has told of. Null before the first look.</summary>
        private Dictionary<ushort, ItemBase>? _told;

        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public void ServerSelectItem(ushort itemSerial) => ServerCall.Here("Player.CurrentItem of LabAPI");

        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public void ServerDropItem(ushort itemSerial, bool isThrowing) => ServerCall.Here("Player.DropItem of LabAPI");

        /// <summary>The same inventory with an item in it that may have come since the last frame.</summary>
        internal Inventory With(ItemBase? item)
        {
            if (item is not null)
                UserInventory.Items.TryAdd(item.ItemSerial, item);
            return this;
        }

        internal void Refresh(ReferenceHub hub)
        {
            SdkPlayer player = hub.Player;
            RefreshAmmo(player);
            var carried = player.Exists ? player.Inventory.Snapshots.ToDictionary(item => (ushort)item.Serial, item => (ItemType)item.ItemTypeId) : [];
            foreach (ushort gone in UserInventory.Items.Keys.Where(serial => !carried.ContainsKey(serial)).ToArray())
                UserInventory.Items.Remove(gone);
            foreach (var (serial, type) in carried)
                if (!UserInventory.Items.TryGetValue(serial, out ItemBase? known) || known.ItemTypeId != type)
                    UserInventory.Items[serial] = ItemBase.Of(player, type, serial);
            Tell(hub);
        }

        private void RefreshAmmo(SdkPlayer player)
        {
            if (!player.Exists)
                return;
            var ammo = player.Inventory.Ammo.ToDictionary(kind => (ItemType)kind.ItemTypeId, kind => (ushort)kind.Amount);
            if (SendAmmoNextFrame)
            {
                SendAmmoNextFrame = false;
                foreach (var (type, amount) in UserInventory.ReserveAmmo)
                    if (ammo.GetValueOrDefault(type) != amount && player.Inventory.TrySetAmmo((sdk::SLForge.SDK.Features.Items.ItemTypeId)type, amount))
                        ammo[type] = amount;
            }
            UserInventory.ReserveAmmo.Clear();
            foreach (var (type, amount) in ammo)
                UserInventory.ReserveAmmo[type] = amount;
        }

        private void Tell(ReferenceHub hub)
        {
            Dictionary<ushort, ItemBase> before = _told ?? UserInventory.Items;
            _told = new(UserInventory.Items);
            foreach (var (serial, item) in before)
                if (!_told.ContainsKey(serial))
                    InventoryExtensions.TellRemoved(hub, item);
            foreach (var (serial, item) in _told)
                if (!before.ContainsKey(serial))
                    InventoryExtensions.TellAdded(hub, item);
        }
    }
}
