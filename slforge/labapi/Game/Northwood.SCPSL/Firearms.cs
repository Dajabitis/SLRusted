extern alias sdk;
using InventorySystem.Items.Firearms.Attachments;
using InventorySystem.Items.Firearms.Attachments.Components;
using SdkDetails = sdk::SLForge.SDK.Features.Items.FirearmDetails;
using SdkFirearm = sdk::SLForge.SDK.Features.Items.Firearm;
using SdkItemType = sdk::SLForge.SDK.Features.Items.ItemTypeId;
using SdkSnapshot = sdk::SLForge.SDK.Features.Items.FirearmSnapshot;

namespace InventorySystem.Items.Firearms
{
    /// <summary>A firearm in a player's inventory. It knows its state and attachments, but has none of the
    /// game's modules.</summary>
    public class Firearm : ItemBase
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
    }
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
