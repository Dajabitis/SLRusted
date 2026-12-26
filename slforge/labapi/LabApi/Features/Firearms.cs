using InventorySystem.Items;
using InventorySystem.Items.Firearms;
using InventorySystem.Items.Firearms.Attachments;
using InventorySystem.Items.Firearms.Attachments.Components;

namespace LabApi.Features.Wrappers;

/// <summary>A firearm in a player's inventory. Its state is read from the server each time; in events that
/// hold an action it is that of the last frame, and changes wait for the next one.</summary>
public class FirearmItem : Item
{
    internal FirearmItem(ItemBase item) : base(item) { }

    public new Firearm Base => (Firearm)base.Base;

    public InventorySystem.Items.Firearms.Modules.ModuleBase[] Modules => Base.Modules;

    public float Weight => Base.Read().Details.Weight;
    public float Length => Base.Read().Details.Length;
    public bool IsReloading => Base.Read().Details.IsReloading;
    public bool IsUnloading => Base.Read().Details.IsUnloading;
    public bool IsReloadingOrUnloading => Base.Read().Details is { IsReloading: true } or { IsUnloading: true };
    public ItemType AmmoType => (ItemType?)(int?)Base.Read().Details.AmmoType ?? ItemType.None;
    public int MaxAmmo => Base.Read().Details.MaxAmmo;
    /// <summary>Whether it fires from the magazine, without a chamber.</summary>
    public bool OpenBolt => Base.Read().Details.HasOpenBolt;
    public int ChamberMax => Base.Read().Details.MaxChambered;

    /// <summary>In the magazine, tube or cylinder. It may be more than <see cref="MaxAmmo"/>.</summary>
    public int StoredAmmo { get => Base.Read().State.MagazineAmmo; set => Base.Do(gun => gun.TrySetStoredAmmo(value)); }

    /// <summary>It can only be set for ordinary automatic firearms, as can the three below.</summary>
    public int ChamberedAmmo { get => Base.Read().State.ChamberedAmmo; set => Base.Do(gun => gun.TrySetChambered(value)); }
    public bool Cocked { get => Base.Read().State.IsCocked; set => Base.Do(gun => gun.TrySetCocked(value)); }
    public bool BoltLocked { get => Base.Read().Details.IsBoltLocked; set => Base.Do(gun => gun.TrySetBoltLocked(value)); }
    /// <summary>The rounds of a magazine that is taken out go back to the player.</summary>
    public bool MagazineInserted { get => Base.Read().Details.HasMagazine; set => Base.Do(gun => gun.TrySetMagazine(value)); }

    public bool FlashlightEnabled { get => Base.Read().Details.IsFlashlightOn; set => Base.Do(gun => gun.TrySetFlashlight(value)); }

    public uint AttachmentsCode { get => Base.GetCurrentAttachmentsCode(); set => Base.ApplyAttachmentsCode(value, true); }
    public Attachment[] Attachments => Base.Attachments;
    public IEnumerable<AttachmentName> AvailableAttachmentsNames => Attachments.Select(attachment => attachment.Name);
    public IEnumerable<Attachment> ActiveAttachments => Attachments.Where(attachment => attachment.IsEnabled);

    public bool CheckAttachmentsCode(uint code) => ValidateAttachmentsCode(code) == code;
    public bool CheckAttachmentsCode(params AttachmentName[] attachments) => CheckAttachmentsCode(GetCodeFromAttachmentNamesRaw(attachments));
    public uint ValidateAttachmentsCode(uint code) => Base.ValidateAttachmentsCode(code);
    public uint ValidateAttachmentsCode(params AttachmentName[] attachments) => ValidateAttachmentsCode(GetCodeFromAttachmentNamesRaw(attachments));
    public uint GetCodeFromAttachmentNamesRaw(AttachmentName[] attachments) =>
        Attachments.Where(attachment => attachments.Contains(attachment.Name)).Aggregate(0u, (code, attachment) => code | 1u << attachment.Index);

    /// <summary>Whether it has started. It has to be in hand; false when it has to wait for the server.</summary>
    public bool Reload()
    {
        bool started = false;
        Base.Do(gun => started = gun.TryReload());
        return started;
    }

    /// <inheritdoc cref="Reload"/>
    public bool Unload()
    {
        bool started = false;
        Base.Do(gun => started = gun.TryUnload());
        return started;
    }
}

public class RevolverFirearm : FirearmItem { internal RevolverFirearm(ItemBase item) : base(item) { } }
public class ShotgunFirearm : FirearmItem { internal ShotgunFirearm(ItemBase item) : base(item) { } }
public class ParticleDisruptorFirearm : FirearmItem { internal ParticleDisruptorFirearm(ItemBase item) : base(item) { } }
public class Scp127Firearm : FirearmItem { internal Scp127Firearm(ItemBase item) : base(item) { } }
