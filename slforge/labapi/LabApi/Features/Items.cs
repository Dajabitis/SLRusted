using System.Diagnostics.CodeAnalysis;
using InventorySystem.Items;
using InventorySystem.Items.Usables.Scp330;

namespace LabApi.Features.Wrappers;

/// <summary>An item in a player's inventory.</summary>
public class Item
{
    internal Item(ItemBase item) => Base = item;

    internal static Item Of(ItemBase item) => item.ItemTypeId switch
    {
        ItemType.Coin => new CoinItem(item),
        ItemType.MicroHID => new MicroHIDItem(item),
        ItemType.SCP330 => new Scp330Item(item),
        ItemType.Medkit or ItemType.Adrenaline or ItemType.Painkillers or ItemType.SCP500 or ItemType.SCP207
            or ItemType.AntiSCP207 or ItemType.SCP268 or ItemType.SCP1853 or ItemType.SCP1576
            or ItemType.SCP244a or ItemType.SCP244b or ItemType.SCP1344 => new UsableItem(item),
        ItemType.Jailbird => new JailbirdItem(item),
        ItemType.Radio => new RadioItem(item),
        ItemType.Flashlight or ItemType.Lantern => new LightItem(item),
        ItemType.ArmorLight or ItemType.ArmorCombat or ItemType.ArmorHeavy => new BodyArmorItem(item),
        ItemType.GrenadeHE or ItemType.GrenadeFlash or ItemType.SCP018 or ItemType.SCP2176 => new ThrowableItem(item),
        >= ItemType.KeycardJanitor and <= ItemType.KeycardO5 => new KeycardItem(item),
        ItemType.GunRevolver => new RevolverFirearm(item),
        ItemType.GunShotgun => new ShotgunFirearm(item),
        ItemType.ParticleDisruptor => new ParticleDisruptorFirearm(item),
        ItemType.GunSCP127 => new Scp127Firearm(item),
        var type when type.IsFirearm() => new FirearmItem(item),
        _ => new Item(item),
    };

    public ItemBase Base { get; }
    public ItemType Type => Base.ItemTypeId;
    public ushort Serial => Base.ItemSerial;
    public ItemCategory Category => Base.Category;
    public Player? CurrentOwner => Player.Find(Base.Holder.NetId);
    public bool IsEquipped => CurrentOwner?.CurrentItem?.Serial == Serial;

    /// <summary>What all players carry.</summary>
    public static IReadOnlyCollection<Item> List => [.. Player.List.SelectMany(player => player.Items)];
    public static Item? Get(ushort serial) => List.FirstOrDefault(item => item.Serial == serial);
    public static bool TryGet(ushort serial, [NotNullWhen(true)] out Item? item) => (item = Get(serial)) is not null;
    public static IEnumerable<Item> GetAll(ItemType type) => List.Where(item => item.Type == type);
    public static IEnumerable<Item> GetAll(ItemCategory category) => List.Where(item => item.Category == category);

    /// <summary>Null when nobody carries it.</summary>
    public Pickup? DropItem() => CurrentOwner?.DropItem(this);

    /// <summary>No longer in the inventory it was in.</summary>
    public bool IsDestroyed => !Base.Holder.Exists || !Base.Holder.Inventory.TryGetItem(Serial, out _);
}


/// <summary>In events that hold an action, it shows what was read last, as does <see cref="RadioItem"/>.</summary>
public class JailbirdItem : Item
{
    internal JailbirdItem(ItemBase item) : base(item) { }
    public new InventorySystem.Items.Jailbird.JailbirdItem Base => (InventorySystem.Items.Jailbird.JailbirdItem)base.Base;
    public InventorySystem.Items.Jailbird.JailbirdWearState WearState => Base.Wear;
    public int TotalChargesPerformed => Base.TotalChargesPerformed;
    public bool IsCharging => Base.MovementOverrideActive;
    public void Reset() => Base.ServerReset();
}

public class RadioItem : Item
{
    internal RadioItem(ItemBase item) : base(item) { }
    public new InventorySystem.Items.Radio.RadioItem Base => (InventorySystem.Items.Radio.RadioItem)base.Base;
    /// <summary>On, and with something left in the battery.</summary>
    public bool IsUsable => Base.IsUsable;
    /// <summary>From 0 to 100.</summary>
    public byte BatteryPercent { get => Base.BatteryPercent; set => Base.BatteryPercent = value; }
    public InventorySystem.Items.Radio.RadioMessages.RadioRangeLevel RangeLevel => Base.RangeLevel;
}

public class LightItem : Item { internal LightItem(ItemBase item) : base(item) { } }
public class BodyArmorItem : Item { internal BodyArmorItem(ItemBase item) : base(item) { } }
public class ThrowableItem : Item { internal ThrowableItem(ItemBase item) : base(item) { } }
public class KeycardItem : Item { internal KeycardItem(ItemBase item) : base(item) { } }
public class CoinItem : Item { internal CoinItem(ItemBase item) : base(item) { } }

/// <summary>An item with a use of its own, such as a medkit.</summary>
public class UsableItem : Item { internal UsableItem(ItemBase item) : base(item) { } }

/// <summary>The bag of candies.</summary>
public class Scp330Item : UsableItem
{
    internal Scp330Item(ItemBase item) : base(item) { }

    public void SetCandies(IEnumerable<CandyKindID> candies, bool sync = true) =>
        Base.Holder.Inventory.TrySetCandies(Serial, [.. candies.Select(candy => (byte)candy)]);
}

public class MicroHIDItem : Item
{
    internal MicroHIDItem(ItemBase item) : base(item) { }

    /// <summary>From 0 to 1.</summary>
    public float Energy { set => Base.Holder.Inventory.TrySetEnergy(Serial, value); }
}
