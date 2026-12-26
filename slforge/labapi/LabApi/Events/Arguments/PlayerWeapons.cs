using LabApi.Features.Wrappers;

namespace LabApi.Events.Arguments.PlayerEvents
{
    using Interfaces;

    public class PlayerShootingWeaponEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerShootingWeaponEventArgs(Player player, FirearmItem firearmItem) =>
            (Player, FirearmItem) = (player, firearmItem);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public Item Weapon => FirearmItem;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerShotWeaponEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerShotWeaponEventArgs(Player player, FirearmItem firearmItem) =>
            (Player, FirearmItem) = (player, firearmItem);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public Item Weapon => FirearmItem;
    }

    public class PlayerDryFiredWeaponEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerDryFiredWeaponEventArgs(Player player, FirearmItem firearmItem) =>
            (Player, FirearmItem) = (player, firearmItem);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public Item Weapon => FirearmItem;
    }

    /// <summary>Only for a reload that the game allows.</summary>
    public class PlayerReloadingWeaponEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerReloadingWeaponEventArgs(Player player, FirearmItem firearmItem) =>
            (Player, FirearmItem) = (player, firearmItem);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public Item Weapon => FirearmItem;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerReloadedWeaponEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerReloadedWeaponEventArgs(Player player, FirearmItem firearmItem) =>
            (Player, FirearmItem) = (player, firearmItem);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public Item Weapon => FirearmItem;
    }

    /// <summary>Only for what the game allows.</summary>
    public class PlayerUnloadingWeaponEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerUnloadingWeaponEventArgs(Player player, FirearmItem firearmItem) =>
            (Player, FirearmItem) = (player, firearmItem);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public Item Weapon => FirearmItem;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerUnloadedWeaponEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerUnloadedWeaponEventArgs(Player player, FirearmItem firearmItem) =>
            (Player, FirearmItem) = (player, firearmItem);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public Item Weapon => FirearmItem;
    }

    public class PlayerTogglingWeaponFlashlightEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerTogglingWeaponFlashlightEventArgs(Player player, FirearmItem firearmItem, bool newState) =>
            (Player, FirearmItem, NewState) = (player, firearmItem, newState);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public bool NewState { get; set; }
        public Item Item => FirearmItem;
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerToggledWeaponFlashlightEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerToggledWeaponFlashlightEventArgs(Player player, FirearmItem firearmItem, bool newState) =>
            (Player, FirearmItem, NewState) = (player, firearmItem, newState);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public bool NewState { get; }
        public Item Item => FirearmItem;
    }

    /// <summary>At a workstation. The server makes the code valid.</summary>
    public class PlayerChangingAttachmentsEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerChangingAttachmentsEventArgs(Player player, FirearmItem firearmItem, uint oldAttachments, uint newAttachments) =>
            (Player, FirearmItem, OldAttachments, NewAttachments) = (player, firearmItem, oldAttachments, newAttachments);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public uint OldAttachments { get; }
        public uint NewAttachments { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerChangedAttachmentsEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerChangedAttachmentsEventArgs(Player player, FirearmItem firearmItem, uint oldAttachments, uint newAttachments) =>
            (Player, FirearmItem, OldAttachments, NewAttachments) = (player, firearmItem, oldAttachments, newAttachments);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public uint OldAttachments { get; }
        public uint NewAttachments { get; }
    }

    public class PlayerDryFiringWeaponEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerDryFiringWeaponEventArgs(Player player, FirearmItem firearmItem) =>
            (Player, FirearmItem) = (player, firearmItem);
        public Player Player { get; }
        public FirearmItem FirearmItem { get; }
        public Item Weapon => FirearmItem;
        public bool IsAllowed { get; set; } = true;
    }
}
