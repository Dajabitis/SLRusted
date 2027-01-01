using System.Diagnostics.CodeAnalysis;
using InventorySystem.Items;
using InventorySystem.Items.Usables.Scp330;

namespace LabApi.Features.Wrappers;

/// <summary>An item in a player's inventory.</summary>
public class Item
{
    private Reading<ItemState>? _state;

    internal Item(ItemBase item) => Base = item;

    private protected ItemState State =>
        (_state ??= new(() => Base.Holder.Exists ? GameWorld.Ask<ItemState>(new { Op = "item", Serial }, Base.Holder) : null)).Now;

    internal static Item Of(ItemBase item) => item.ItemTypeId switch
    {
        ItemType.Coin => new CoinItem(item),
        ItemType.MicroHID => new MicroHIDItem(item),
        ItemType.SCP330 => new Scp330Item(item),
        ItemType.Medkit => new MedkitItem(item),
        ItemType.Adrenaline => new AdrenalineItem(item),
        ItemType.Painkillers => new PainkillersItem(item),
        ItemType.SCP500 => new Scp500Item(item),
        ItemType.SCP207 => new Scp207Item(item),
        ItemType.AntiSCP207 => new AntiScp207Item(item),
        ItemType.SCP268 => new Scp268Item(item),
        ItemType.SCP1853 => new Scp1853Item(item),
        ItemType.SCP1576 => new Scp1576Item(item),
        ItemType.SCP244a or ItemType.SCP244b => new Scp244Item(item),
        ItemType.SCP1344 => new Scp1344Item(item),
        ItemType.Jailbird => new JailbirdItem(item),
        ItemType.Radio => new RadioItem(item),
        ItemType.Flashlight => new FlashlightItem(item),
        ItemType.Lantern => new LanternItem(item),
        ItemType.ArmorLight or ItemType.ArmorCombat or ItemType.ArmorHeavy => new BodyArmorItem(item),
        ItemType.GrenadeHE or ItemType.GrenadeFlash or ItemType.SCP018 or ItemType.SCP2176 => new ThrowableItem(item),
        >= ItemType.KeycardJanitor and <= ItemType.KeycardO5 => new KeycardItem(item),
        ItemType.GunRevolver => new RevolverFirearm(item),
        ItemType.GunShotgun => new ShotgunFirearm(item),
        ItemType.ParticleDisruptor => new ParticleDisruptorFirearm(item),
        ItemType.GunSCP127 => new Scp127Firearm(item),
        var type when type.IsFirearm() => new FirearmItem(item),
        _ when item.Category == ItemCategory.Ammo => new AmmoItem(item),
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

public class LightItem : Item
{
    internal LightItem(ItemBase item) : base(item) { }
    public bool IsEmitting => State.Emitting ?? false;
}
public class FlashlightItem : LightItem { internal FlashlightItem(ItemBase item) : base(item) { } }
public class LanternItem : LightItem { internal LanternItem(ItemBase item) : base(item) { } }
public class AmmoItem : Item { internal AmmoItem(ItemBase item) : base(item) { } }
public class BodyArmorItem : Item { internal BodyArmorItem(ItemBase item) : base(item) { } }
public class ThrowableItem : Item { internal ThrowableItem(ItemBase item) : base(item) { } }
public class KeycardItem : Item
{
    internal KeycardItem(ItemBase item) : base(item) { }
    public Interactables.Interobjects.DoorUtils.DoorPermissionFlags Permissions => (Interactables.Interobjects.DoorUtils.DoorPermissionFlags)State.Permissions;
}
public class CoinItem : Item
{
    internal CoinItem(ItemBase item) : base(item) { }
    /// <summary>True for heads. Null before the first flip.</summary>
    public bool? LastFlipResult => State.Tails is { } isTails ? !isTails : null;
}

/// <summary>An item with a use of its own, such as a medkit.</summary>
public class UsableItem : Item { internal UsableItem(ItemBase item) : base(item) { } }

/// <summary>One that is gone after its use.</summary>
public class ConsumableItem : UsableItem { internal ConsumableItem(ItemBase item) : base(item) { } }
public class MedkitItem : ConsumableItem { internal MedkitItem(ItemBase item) : base(item) { } }
public class AdrenalineItem : ConsumableItem { internal AdrenalineItem(ItemBase item) : base(item) { } }
public class PainkillersItem : ConsumableItem { internal PainkillersItem(ItemBase item) : base(item) { } }
public class Scp500Item : ConsumableItem { internal Scp500Item(ItemBase item) : base(item) { } }
public class Scp207Item : ConsumableItem { internal Scp207Item(ItemBase item) : base(item) { } }
public class AntiScp207Item : ConsumableItem { internal AntiScp207Item(ItemBase item) : base(item) { } }
public class Scp1853Item : ConsumableItem { internal Scp1853Item(ItemBase item) : base(item) { } }
public class Scp1576Item : UsableItem { internal Scp1576Item(ItemBase item) : base(item) { } }
public class Scp244Item : UsableItem { internal Scp244Item(ItemBase item) : base(item) { } }

public class Scp268Item : UsableItem
{
    internal Scp268Item(ItemBase item) : base(item) { }
    public bool IsWorn => State.Worn;
}

public class Scp1344Item : UsableItem
{
    internal Scp1344Item(ItemBase item) : base(item) { }
    public bool IsWorn => State.Worn;
}

/// <summary>The bag of candies.</summary>
public class Scp330Item : UsableItem
{
    internal Scp330Item(ItemBase item) : base(item) { }

    public const int MaxCandies = 6;

    public IReadOnlyList<CandyKindID> Candies => [.. State.Candies?.Select(candy => (CandyKindID)candy) ?? []];

    /// <summary>The first six. A bag without candies goes away.</summary>
    public void SetCandies(IEnumerable<CandyKindID> candies, bool sync = true)
    {
        byte[] wanted = [.. candies.Take(MaxCandies).Select(candy => (byte)candy)];
        ServerTurn.Do(() =>
        {
            if (wanted.Length == 0)
                Base.Holder.Inventory.TryRemove(Serial);
            else
                Base.Holder.Inventory.TrySetCandies(Serial, wanted);
            GameWorld.Touch();
        });
    }

    public void AddCandies(IEnumerable<CandyKindID> candies, bool sync = true) => SetCandies([.. Candies, .. candies], sync);
    public void RemoveCandies(IEnumerable<CandyKindID> candies, bool sync = true)
    {
        List<CandyKindID> left = [.. Candies];
        foreach (CandyKindID candy in candies)
            left.Remove(candy);
        SetCandies(left, sync);
    }
}

public class MicroHIDItem : Item
{
    internal MicroHIDItem(ItemBase item) : base(item) { }

    /// <summary>From 0 to 1.</summary>
    public float Energy
    {
        get => State.Energy ?? 0;
        set => ServerTurn.Do(() =>
        {
            Base.Holder.Inventory.TrySetEnergy(Serial, value);
            GameWorld.Touch();
        });
    }
    /// <summary>Burnt out.</summary>
    public bool IsBroken => State.Broken;
    /// <summary>From 0 to 1.</summary>
    public float WindUpProgress => State.Windup ?? 0;
}
