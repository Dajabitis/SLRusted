using InventorySystem.Items.Usables.Scp330;
using InventorySystem.Items;
using LabApi.Features.Wrappers;
using RadioRangeLevel = InventorySystem.Items.Radio.RadioMessages.RadioRangeLevel;

namespace LabApi.Events.Arguments.PlayerEvents
{
    using Interfaces;

    public class PlayerFlippingCoinEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerFlippingCoinEventArgs(Player player, CoinItem coin) => (Player, CoinItem) = (player, coin);
        public Player Player { get; }
        public CoinItem CoinItem { get; }
        public Item Item => CoinItem;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerUsingItemEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerUsingItemEventArgs(Player player, UsableItem item) => (Player, UsableItem) = (player, item);
        public Player Player { get; }
        public UsableItem UsableItem { get; }
        public Item Item => UsableItem;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerUsedItemEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerUsedItemEventArgs(Player player, UsableItem item) => (Player, UsableItem) = (player, item);
        public Player Player { get; }
        public UsableItem UsableItem { get; }
        public Item Item => UsableItem;
    }

    /// <summary>Not for armor, ammo and candies.</summary>
    public class PlayerPickingUpItemEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerPickingUpItemEventArgs(Player player, Pickup pickup) => (Player, Pickup) = (player, pickup);
        public Player Player { get; }
        public Pickup Pickup { get; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>An item is null for empty hands.</summary>
    public class PlayerChangingItemEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerChangingItemEventArgs(Player player, Item? oldItem, Item? newItem) => (Player, OldItem, NewItem) = (player, oldItem, newItem);
        public Player Player { get; }
        public Item? OldItem { get; }
        public Item? NewItem { get; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>An item is null for empty hands.</summary>
    public class PlayerChangedItemEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerChangedItemEventArgs(Player player, Item? oldItem, Item? newItem) => (Player, OldItem, NewItem) = (player, oldItem, newItem);
        public Player Player { get; }
        public Item? OldItem { get; }
        public Item? NewItem { get; }
    }

    public class PlayerDroppingItemEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerDroppingItemEventArgs(Player player, Item item, bool isThrown) =>
            (Player, Item, Throw) = (player, item, isThrown);
        public Player Player { get; }
        public Item Item { get; }
        public bool Throw { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerDroppedItemEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerDroppedItemEventArgs(Player player, Pickup pickup, bool isThrown) =>
            (Player, Pickup, Throw) = (player, pickup, isThrown);
        public Player Player { get; }
        public Pickup Pickup { get; }
        public bool Throw { get; }
    }

    public class PlayerPickedUpItemEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerPickedUpItemEventArgs(Player player, Item item) =>
            (Player, Item) = (player, item);
        public Player Player { get; }
        public Item Item { get; }
    }

    public class PlayerThrowingProjectileEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerThrowingProjectileEventArgs(Player player, ThrowableItem throwableItem, bool fullForce) =>
            (Player, ThrowableItem, FullForce) = (player, throwableItem, fullForce);
        public Player Player { get; }
        public ThrowableItem ThrowableItem { get; }
        public bool FullForce { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerThrewProjectileEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerThrewProjectileEventArgs(Player player, ThrowableItem throwableItem, Projectile projectile, bool fullForce) =>
            (Player, ThrowableItem, Projectile, FullForce) = (player, throwableItem, projectile, fullForce);
        public Player Player { get; }
        public ThrowableItem ThrowableItem { get; }
        public Projectile Projectile { get; }
        public bool FullForce { get; }
    }

    public class PlayerCancelledUsingItemEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerCancelledUsingItemEventArgs(Player player, UsableItem usableItem) =>
            (Player, UsableItem) = (player, usableItem);
        public Player Player { get; }
        public UsableItem UsableItem { get; }
    }

    public class PlayerToggledRadioEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerToggledRadioEventArgs(Player player, RadioItem radioItem, bool newState) =>
            (Player, RadioItem, NewState) = (player, radioItem, newState);
        public Player Player { get; }
        public RadioItem RadioItem { get; }
        public bool NewState { get; }
    }

    public class PlayerInteractingScp330EventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerInteractingScp330EventArgs(Player player, int uses, CandyKindID candyType) =>
            (Player, Uses, CandyType) = (player, uses, candyType);
        public Player Player { get; }
        public int Uses { get; }
        public CandyKindID CandyType { get; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>Another type than the one asked for is not dropped.</summary>
    public class PlayerDroppingAmmoEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerDroppingAmmoEventArgs(Player player, ItemType type, int amount) =>
            (Player, Type, Amount) = (player, type, amount);
        public Player Player { get; }
        public ItemType Type { get; }
        public int Amount { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>Once for each box.</summary>
    public class PlayerDroppedAmmoEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerDroppedAmmoEventArgs(Player player, ItemType type, int amount, AmmoPickup ammoPickup) =>
            (Player, Type, Amount, AmmoPickup) = (player, type, amount, ammoPickup);
        public Player Player { get; }
        public ItemType Type { get; }
        public int Amount { get; }
        public AmmoPickup AmmoPickup { get; }
        public Pickup Pickup => AmmoPickup;
    }

    /// <summary>Of any pickup. For ammo and armor <c>SearchingAmmo</c> and <c>SearchingArmor</c> come as well.</summary>
    public class PlayerSearchingPickupEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerSearchingPickupEventArgs(Player player, Pickup pickup) =>
            (Player, Pickup) = (player, pickup);
        public Player Player { get; }
        public Pickup Pickup { get; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>Comes before the server knows whether the player may have it.</summary>
    public class PlayerSearchedPickupEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerSearchedPickupEventArgs(Player player, Pickup pickup) =>
            (Player, Pickup) = (player, pickup);
        public Player Player { get; }
        public Pickup Pickup { get; }
    }

    public class PlayerSearchingAmmoEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerSearchingAmmoEventArgs(Player player, AmmoPickup ammoPickup) =>
            (Player, AmmoPickup) = (player, ammoPickup);
        public Player Player { get; }
        public AmmoPickup AmmoPickup { get; }
        public Pickup Pickup => AmmoPickup;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerSearchedAmmoEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerSearchedAmmoEventArgs(Player player, AmmoPickup ammoPickup) =>
            (Player, AmmoPickup) = (player, ammoPickup);
        public Player Player { get; }
        public AmmoPickup AmmoPickup { get; }
        public Pickup Pickup => AmmoPickup;
    }

    public class PlayerSearchingArmorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerSearchingArmorEventArgs(Player player, BodyArmorPickup bodyArmorPickup) =>
            (Player, BodyArmorPickup) = (player, bodyArmorPickup);
        public Player Player { get; }
        public BodyArmorPickup BodyArmorPickup { get; }
        public Pickup Pickup => BodyArmorPickup;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerSearchedArmorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerSearchedArmorEventArgs(Player player, BodyArmorPickup bodyArmorPickup) =>
            (Player, BodyArmorPickup) = (player, bodyArmorPickup);
        public Player Player { get; }
        public BodyArmorPickup BodyArmorPickup { get; }
        public Pickup Pickup => BodyArmorPickup;
    }

    /// <summary>What the player does not take stays in the box.</summary>
    public class PlayerPickingUpAmmoEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerPickingUpAmmoEventArgs(Player player, ItemType ammoType, ushort ammoAmount, AmmoPickup ammoPickup) =>
            (Player, AmmoType, AmmoAmount, AmmoPickup) = (player, ammoType, ammoAmount, ammoPickup);
        public Player Player { get; }
        public ItemType AmmoType { get; }
        public ushort AmmoAmount { get; set; }
        public AmmoPickup AmmoPickup { get; }
        public Pickup Pickup => AmmoPickup;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerPickedUpAmmoEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerPickedUpAmmoEventArgs(Player player, ItemType ammoType, ushort ammoAmount, AmmoPickup? ammoPickup) =>
            (Player, AmmoType, AmmoAmount, AmmoPickup) = (player, ammoType, ammoAmount, ammoPickup);
        public Player Player { get; }
        public ItemType AmmoType { get; }
        public ushort AmmoAmount { get; }
        public AmmoPickup? AmmoPickup { get; }
        public Pickup? Pickup => AmmoPickup;
    }

    public class PlayerPickingUpArmorEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerPickingUpArmorEventArgs(Player player, BodyArmorPickup bodyArmorPickup) =>
            (Player, BodyArmorPickup) = (player, bodyArmorPickup);
        public Player Player { get; }
        public BodyArmorPickup BodyArmorPickup { get; }
        public Pickup Pickup => BodyArmorPickup;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerPickedUpArmorEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerPickedUpArmorEventArgs(Player player, BodyArmorItem? bodyArmorItem) =>
            (Player, BodyArmorItem) = (player, bodyArmorItem);
        public Player Player { get; }
        public BodyArmorItem? BodyArmorItem { get; }
        public Item? Item => BodyArmorItem;
    }

    public class PlayerPickingUpScp330EventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerPickingUpScp330EventArgs(Player player, Scp330Pickup candyPickup) =>
            (Player, CandyPickup) = (player, candyPickup);
        public Player Player { get; }
        public Scp330Pickup CandyPickup { get; }
        public Pickup Pickup => CandyPickup;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerPickedUpScp330EventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerPickedUpScp330EventArgs(Player player, Scp330Pickup candyPickup, Scp330Item? candyItem) =>
            (Player, CandyPickup, CandyItem) = (player, candyPickup, candyItem);
        public Player Player { get; }
        public Scp330Pickup CandyPickup { get; }
        public Scp330Item? CandyItem { get; }
        public Pickup Pickup => CandyPickup;
        public Item? Item => CandyItem;
    }

    public class PlayerTogglingRadioEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerTogglingRadioEventArgs(Player player, RadioItem radioItem, bool newState) =>
            (Player, RadioItem, NewState) = (player, radioItem, newState);
        public Player Player { get; }
        public RadioItem RadioItem { get; }
        public bool NewState { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerChangingRadioRangeEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerChangingRadioRangeEventArgs(Player player, RadioItem radioItem, RadioRangeLevel range) =>
            (Player, RadioItem, Range) = (player, radioItem, range);
        public Player Player { get; }
        public RadioItem RadioItem { get; }
        public RadioRangeLevel Range { get; set; }
        public Item Radio => RadioItem;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerChangedRadioRangeEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerChangedRadioRangeEventArgs(Player player, RadioItem radioItem, RadioRangeLevel range) =>
            (Player, RadioItem, Range) = (player, radioItem, range);
        public Player Player { get; }
        public RadioItem RadioItem { get; }
        public RadioRangeLevel Range { get; }
        public Item Radio => RadioItem;
    }

    public class PlayerTogglingFlashlightEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerTogglingFlashlightEventArgs(Player player, LightItem lightItem, bool newState) =>
            (Player, LightItem, NewState) = (player, lightItem, newState);
        public Player Player { get; }
        public LightItem LightItem { get; }
        public bool NewState { get; set; }
        public Item Item => LightItem;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerToggledFlashlightEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerToggledFlashlightEventArgs(Player player, LightItem lightItem, bool newState) =>
            (Player, LightItem, NewState) = (player, lightItem, newState);
        public Player Player { get; }
        public LightItem LightItem { get; }
        public bool NewState { get; }
        public Item Item => LightItem;
    }
}
