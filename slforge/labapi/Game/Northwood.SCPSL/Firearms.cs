extern alias sdk;
using InventorySystem.Items.Firearms.Attachments;
using InventorySystem.Items.Firearms.Attachments.Components;
using SdkDetails = sdk::SLForge.SDK.Features.Items.FirearmDetails;
using SdkFirearm = sdk::SLForge.SDK.Features.Items.Firearm;
using SdkItemType = sdk::SLForge.SDK.Features.Items.ItemTypeId;
using SdkSnapshot = sdk::SLForge.SDK.Features.Items.FirearmSnapshot;

namespace InventorySystem.Items.Firearms
{
    /// <summary>A firearm in a player's inventory.</summary>
    public class Firearm : Autosync.ModularAutosyncItem
    {
        /// <summary>What was read last, for when the server cannot be asked.</summary>
        private static readonly Dictionary<ushort, (SdkSnapshot State, SdkDetails Details)> Known = [];

        internal Firearm() { }

        internal static void ForgetAll() => Known.Clear();

        internal (SdkSnapshot State, SdkDetails Details) Read()
        {
            if (ServerTurn.IsOpen && TryGetSdk(out SdkFirearm gun) && gun.TryRead(out var state) && gun.TryReadDetails(out var details))
                return Known[ItemSerial] = (state, details);
            return Known.GetValueOrDefault(ItemSerial);
        }

        internal void Do(Action<SdkFirearm> action) => ServerTurn.Do(() =>
        {
            if (TryGetSdk(out SdkFirearm gun))
                action(gun);
        });

        private bool TryGetSdk(out SdkFirearm gun)
        {
            gun = default;
            return Holder.Exists && Holder.Inventory.TryGetItem(ItemSerial, out var item) && item.TryAsFirearm(out gun);
        }

        public Attachment[] Attachments => field ??= [.. AttachmentsUtils.Table(ItemTypeId)
            .Select((attachment, index) => new Attachment(this, (AttachmentName)attachment.Name, (AttachmentSlot)attachment.Slot, (byte)index))];

        /// <summary>Its magazine and what its shots start from. The game has more modules.</summary>
        public Modules.ModuleBase[] Modules => field ??= ModulesOf();

        private Modules.ModuleBase[] ModulesOf()
        {
            List<Modules.ModuleBase> modules = [];
            if (ItemTypeId is not (ItemType.GunRevolver or ItemType.GunShotgun or ItemType.ParticleDisruptor))
                modules.Add(new Modules.MagazineModule(this));
            if (ItemTypeId == ItemType.GunShotgun)
                modules.Add(new Modules.BuckshotHitreg(this));
            else if (ItemTypeId != ItemType.ParticleDisruptor)
                modules.Add(new Modules.SingleBulletHitscan(this));
            return [.. modules];
        }

        public bool TryGetModule<T>(out T? module, bool ignoreSubmodules = true) =>
            (module = Modules.OfType<T>().FirstOrDefault()) is not null;
    }
}

namespace InventorySystem.Items.Firearms
{
    public abstract class FirearmSubcomponentBase : Autosync.SubcomponentBase
    {
        private protected FirearmSubcomponentBase(Firearm firearm) => Firearm = firearm;
        public Firearm Firearm { get; }
    }
}

namespace InventorySystem.Items.Firearms.Modules
{
    public abstract class ModuleBase : FirearmSubcomponentBase
    {
        internal ModuleBase(Firearm firearm) : base(firearm) { }
        public virtual void ServerProcessCmd(Mirror.NetworkReader reader) { }
    }

    public interface IAmmoContainerModule
    {
        int AmmoStored { get; }
        int AmmoMax { get; }
        int GetAmmoStoredForSerial(ushort serial);
    }

    public interface IPrimaryAmmoContainerModule : IAmmoContainerModule
    {
        ItemType AmmoType { get; }
        void ServerModifyAmmo(int amount);
    }

    public class MagazineModule : ModuleBase, IPrimaryAmmoContainerModule
    {
        internal MagazineModule(Firearm firearm) : base(firearm) { }
        public ItemType AmmoType => (ItemType?)(int?)Firearm.Read().Details.AmmoType ?? ItemType.None;
        public int AmmoMax => Firearm.Read().Details.MaxAmmo;
        public int AmmoStored => Firearm.Read().State.MagazineAmmo;
        public bool MagazineInserted => Firearm.Read().Details.HasMagazine;

        public void ServerModifyAmmo(int amt) =>
            Firearm.Do(gun => gun.TrySetStoredAmmo(Math.Max(0, Firearm.Read().State.MagazineAmmo + amt)));

        /// <summary>False for one that nobody carries.</summary>
        public static bool GetMagazineInserted(ushort serial) => Carried(serial)?.Read().Details.HasMagazine == true;
        /// <summary>0 for one that nobody carries.</summary>
        public int GetAmmoStoredForSerial(ushort serial) => Carried(serial)?.Read().State.MagazineAmmo ?? 0;

        /// <summary>Only for a firearm that somebody carries.</summary>
        public void ServerSetInstanceAmmo(ushort serial, int amount)
        {
            Firearm gun = Carried(serial) ?? throw new NotSupportedException($"Nobody carries a firearm with the serial {serial}");
            gun.Do(known => known.TrySetStoredAmmo(Math.Max(0, amount)));
        }

        private static Firearm? Carried(ushort serial) => !ServerTurn.IsOpen ? null : ReferenceHub.Everyone()
            .Where(hub => hub.Player.Exists && hub.Player.Inventory.TryGetItem(serial, out _))
            .Select(hub => ItemBase.Of(hub.Player, hub.Player.Inventory.Snapshots
                .Where(item => item.Serial == serial).Select(item => (ItemType)item.ItemTypeId).FirstOrDefault(ItemType.None), serial) as Firearm)
            .FirstOrDefault();

        public void ServerInsertEmptyMagazine() => Firearm.Do(gun => gun.TrySetMagazine(true));
        /// <summary>Its rounds go back to the player.</summary>
        public void ServerRemoveMagazine() => Firearm.Do(gun => gun.TrySetMagazine(false));
    }

    /// <summary>What a shot starts from, before attachments. It can only be read.</summary>
    public abstract class HitscanHitregModuleBase : ModuleBase
    {
        internal HitscanHitregModuleBase(Firearm firearm) : base(firearm) { }
        public virtual float BaseDamage => Firearm.Read().Details.Hitreg?.Damage ?? 0;
        public virtual float BasePenetration => Firearm.Read().Details.Hitreg?.Penetration ?? 0;
        public virtual float BaseBulletInaccuracy => Firearm.Read().Details.Hitreg?.Inaccuracy ?? 0;
    }

    public class SingleBulletHitscan : HitscanHitregModuleBase { internal SingleBulletHitscan(Firearm firearm) : base(firearm) { } }
    public class BuckshotHitreg : HitscanHitregModuleBase { internal BuckshotHitreg(Firearm firearm) : base(firearm) { } }
}

namespace InventorySystem.Items.Firearms.Attachments
{
    public enum AttachmentName
    {
        None, IronSights, DotSight, HoloSight, NightVisionSight, AmmoSight, ScopeSight, StandardStock,
        ExtendedStock, RetractedStock, LightweightStock, HeavyStock, RecoilReducingStock, Foregrip, Laser,
        Flashlight, AmmoCounter, StandardBarrel, ExtendedBarrel, SoundSuppressor, FlashHider, MuzzleBrake,
        MuzzleBooster, StandardMagFMJ, StandardMagAP, StandardMagJHP, ExtendedMagFMJ, ExtendedMagAP,
        ExtendedMagJHP, DrumMagFMJ, DrumMagAP, DrumMagJHP, LowcapMagFMJ, LowcapMagAP, LowcapMagJHP, CylinderMag5,
        CylinderMag6, CylinderMag7, CarbineBody, RifleBody, ShortBarrel, ShotgunChoke, ShotgunExtendedBarrel,
        NoRifleStock, ShotgunSingleShot, ShotgunDoubleShot,
    }

    public enum AttachmentSlot : byte { Sight, Barrel, SideRail, BottomRail, Ammunition, Stock, Stability, Body, Unassigned = byte.MaxValue }

    public static class AttachmentsUtils
    {
        private static readonly Dictionary<ItemType, sdk::SLForge.SDK.Features.Items.FirearmAttachment[]> Tables = [];

        /// <summary>The attachments a type of firearm can have. They never change while the server runs.</summary>
        internal static sdk::SLForge.SDK.Features.Items.FirearmAttachment[] Table(ItemType type)
        {
            if (Tables.TryGetValue(type, out var known))
                return known;
            return ServerTurn.IsOpen ? Tables[type] = [.. SdkFirearm.AttachmentsOf((SdkItemType)type)] : [];
        }

        public static uint GetCurrentAttachmentsCode(this Firearm firearm) => firearm.Read().State.AttachmentCode;

        /// <summary>The server always makes the code valid.</summary>
        public static void ApplyAttachmentsCode(this Firearm firearm, uint code, bool reValidate) =>
            firearm.Do(gun => gun.TryChangeAttachments(code));

        public static uint GetAttachmentId(ItemType firearmType, AttachmentName attachmentName)
        {
            int index = Array.FindIndex(Table(firearmType), attachment => attachment.Name == (int)attachmentName);
            return index < 0 ? 0 : 1u << index;
        }

        /// <summary>One attachment of each slot: the first of those asked for, or else the first there is.</summary>
        public static uint ValidateAttachmentsCode(this Firearm firearm, uint code) =>
            Table(firearm.ItemTypeId)
                .Select((attachment, index) => (Bit: 1u << index, attachment))
                .Where(entry => !entry.attachment.IsBlacklisted)
                .GroupBy(entry => entry.attachment.Slot)
                .Aggregate(0u, (valid, slot) => valid | (slot.FirstOrDefault(entry => (code & entry.Bit) != 0) is { Bit: not 0 } wanted
                    ? wanted.Bit
                    : slot.First().Bit));
    }
}

namespace InventorySystem.Items.Firearms.Attachments.Components
{
    public class Attachment : UnityEngine.MonoBehaviour
    {
        private readonly Firearm _firearm;

        internal Attachment(Firearm firearm, AttachmentName name, AttachmentSlot slot, byte index) =>
            (_firearm, Name, Slot, Index) = (firearm, name, slot, index);

        public AttachmentName Name { get; }
        public AttachmentSlot Slot { get; }
        /// <summary>Its bit in the code.</summary>
        public byte Index { get; }

        /// <summary>To change it, give the firearm another code.</summary>
        public bool IsEnabled => (_firearm.GetCurrentAttachmentsCode() & 1u << Index) != 0;
    }
}
