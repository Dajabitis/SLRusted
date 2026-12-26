namespace SLForge.SDK.Events;

public sealed partial class PlayerSubscriptions
{
    /// <summary>A player who has no health left. Refused, they stay alive.</summary>
    public ActionHooks<PlayerDyingEvent> Dying => events.Actions.Of<PlayerDyingEvent>(DecisionKinds.Dying);
    /// <summary>A player in the escape zone.</summary>
    public ActionHooks<PlayerEscapingEvent> Escaping => events.Actions.Of<PlayerEscapingEvent>(DecisionKinds.Escape);
    /// <summary>A player who cuffs another one.</summary>
    public ActionHooks<PlayerTargetEvent> Cuffing => events.Actions.Of<PlayerTargetEvent>(DecisionKinds.Cuff, true);
    /// <summary>A player who frees another one.</summary>
    public ActionHooks<PlayerTargetEvent> Uncuffing => events.Actions.Of<PlayerTargetEvent>(DecisionKinds.Cuff, false);
    /// <summary>Where a player starts with a new role.</summary>
    public ActionHooks<PlayerSpawningEvent> Spawning => events.Actions.Of<PlayerSpawningEvent>(DecisionActions.Spawn);
    /// <summary>The items and ammo of a new role.</summary>
    public ActionHooks<LoadoutReceivingEvent> ReceivingLoadout => events.Actions.Of<LoadoutReceivingEvent>(DecisionActions.Loadout);
    /// <summary>A player who turns noclip on or off.</summary>
    public ActionHooks<PlayerToggleEvent> TogglingNoclip => events.Actions.Of<PlayerToggleEvent>(DecisionActions.Noclip);
    public ActionHooks<PlayerKickingEvent> Kicking => events.Actions.Of<PlayerKickingEvent>(DecisionActions.Kick);
    public ActionHooks<PlayerBanningEvent> Banning => events.Actions.Of<PlayerBanningEvent>(DecisionActions.Ban);
    /// <summary>A mute, or its end.</summary>
    public ActionHooks<PlayerMutingEvent> Muting => events.Actions.Of<PlayerMutingEvent>(DecisionActions.Mute);
    /// <summary>A report to the staff of this server.</summary>
    public ActionHooks<PlayerReportingEvent> ReportingPlayer => events.Actions.Of<PlayerReportingEvent>(DecisionActions.ReportPlayer);
    /// <summary>A report to Northwood.</summary>
    public ActionHooks<PlayerReportingEvent> ReportingCheater => events.Actions.Of<PlayerReportingEvent>(DecisionActions.ReportCheater);
}

public sealed partial class EffectSubscriptions
{
    /// <summary>An effect that starts, changes or ends.</summary>
    public ActionHooks<EffectChangingEvent> EffectChanging => events.Actions.Of<EffectChangingEvent>(DecisionKinds.Effects);
}

public sealed partial class InventorySubscriptions
{
    /// <summary>Starting to use the held item.</summary>
    public ActionHooks<ItemUsingEvent> UsingItem => events.Actions.Of<ItemUsingEvent>(DecisionKinds.UseItem);
    public ActionHooks<ItemUsingEvent> FlippingCoin => events.Actions.Of<ItemUsingEvent>(DecisionKinds.Coin);
    public ActionHooks<ItemDroppingEvent> DroppingItem => events.Actions.Of<ItemDroppingEvent>(DecisionKinds.DropItem);
    /// <summary>Taking another item in hand, or none.</summary>
    public ActionHooks<ItemChangingEvent> ChangingItem => events.Actions.Of<ItemChangingEvent>(DecisionKinds.ChangeItem);
    /// <summary>Starting to pick something up.</summary>
    public ActionHooks<PickupActionEvent> SearchingPickup => events.Actions.Of<PickupActionEvent>(DecisionActions.Search);
    /// <summary>Picking up an item, but not armor, ammo or candies.</summary>
    public ActionHooks<PickupActionEvent> PickingUpItem => events.Actions.Of<PickupActionEvent>(DecisionKinds.PickUp);
    public ActionHooks<AmmoPickingUpEvent> PickingUpAmmo => events.Actions.Of<AmmoPickingUpEvent>(DecisionActions.PickUpAmmo);
    public ActionHooks<PickupActionEvent> PickingUpArmor => events.Actions.Of<PickupActionEvent>(DecisionActions.PickUpArmor);
    /// <summary>Picking up a bag of candies.</summary>
    public ActionHooks<PickupActionEvent> PickingUpCandy => events.Actions.Of<PickupActionEvent>(DecisionActions.PickUpCandy);
    /// <summary>Taking a candy from the bowl.</summary>
    public ActionHooks<CandyTakingEvent> TakingCandy => events.Actions.Of<CandyTakingEvent>(DecisionKinds.Candy);
    public ActionHooks<AmmoDroppingEvent> DroppingAmmo => events.Actions.Of<AmmoDroppingEvent>(DecisionActions.DropAmmo);
    /// <summary>Ammo that has been dropped, with its pickup.</summary>
    public IDisposable AmmoDropped(Action<AmmoDroppedEvent> handler, int priority = 0) =>
        events.Actions.Of<AmmoDroppedEvent>(DecisionActions.DroppedAmmo).After(handler, priority);
    /// <summary>Throwing a grenade or the like.</summary>
    public ActionHooks<ProjectileThrowingEvent> ThrowingProjectile => events.Actions.Of<ProjectileThrowingEvent>(DecisionKinds.Throw);
    public ActionHooks<ProjectileExplodingEvent> ProjectileExploding => events.Actions.Of<ProjectileExplodingEvent>(DecisionKinds.Explode);
    public ActionHooks<ItemTogglingEvent> TogglingRadio => events.Actions.Of<ItemTogglingEvent>(DecisionActions.ToggleRadio);
    public ActionHooks<RadioRangeChangingEvent> ChangingRadioRange => events.Actions.Of<RadioRangeChangingEvent>(DecisionActions.RadioRange);
    public ActionHooks<LightTogglingEvent> TogglingFlashlight => events.Actions.Of<LightTogglingEvent>(DecisionActions.ToggleLight);
}

public sealed partial class FirearmSubscriptions
{
    /// <summary>A shot, when the weapon is ready.</summary>
    public ActionHooks<FirearmActionEvent> Shooting => events.Actions.Of<FirearmActionEvent>(DecisionKinds.Shoot);
    /// <summary>A shot without ammo.</summary>
    public ActionHooks<FirearmActionEvent> DryFiring => events.Actions.Of<FirearmActionEvent>(DecisionActions.DryFire);
    public ActionHooks<FirearmActionEvent> Reloading => events.Actions.Of<FirearmActionEvent>(DecisionKinds.Reload, false);
    public ActionHooks<FirearmActionEvent> Unloading => events.Actions.Of<FirearmActionEvent>(DecisionKinds.Reload, true);
    public ActionHooks<LightTogglingEvent> TogglingFlashlight => events.Actions.Of<LightTogglingEvent>(DecisionActions.ToggleWeaponLight);
    public ActionHooks<AttachmentsChangingEvent> ChangingAttachments => events.Actions.Of<AttachmentsChangingEvent>(DecisionActions.Attachments);
}

public sealed partial class FacilitySubscriptions
{
    public ActionHooks<DoorInteractingEvent> InteractingDoor => events.Actions.Of<DoorInteractingEvent>(DecisionKinds.Door);
    public ActionHooks<LockerInteractingEvent> InteractingLocker => events.Actions.Of<LockerInteractingEvent>(DecisionKinds.Locker);
    public ActionHooks<PlayerActionEvent> InteractingElevator => events.Actions.Of<PlayerActionEvent>(DecisionActions.Elevator);
    public ActionHooks<GeneratorUnlockingEvent> UnlockingGenerator => events.Actions.Of<GeneratorUnlockingEvent>(DecisionKinds.Generator);
    /// <summary>The door or the switch of a generator.</summary>
    public ActionHooks<GeneratorInteractingEvent> InteractingGenerator => events.Actions.Of<GeneratorInteractingEvent>(DecisionActions.Generator);
    /// <summary>The cover of the button that starts the Alpha Warhead.</summary>
    public ActionHooks<WarheadButtonUnlockingEvent> UnlockingWarheadButton => events.Actions.Of<WarheadButtonUnlockingEvent>(DecisionKinds.WarheadButton);
    public ActionHooks<WarheadLeverSwitchingEvent> SwitchingWarheadLever => events.Actions.Of<WarheadLeverSwitchingEvent>(DecisionActions.WarheadLever);
    public ActionHooks<WarheadStartingEvent> StartingWarhead => events.Actions.Of<WarheadStartingEvent>(DecisionKinds.WarheadStart);
    public ActionHooks<PlayerActionEvent> StoppingWarhead => events.Actions.Of<PlayerActionEvent>(DecisionKinds.WarheadStop);
    public ActionHooks<TeslaTriggeringEvent> TriggeringTesla => events.Actions.Of<TeslaTriggeringEvent>(DecisionKinds.Tesla);
}

public sealed partial class ServerSubscriptions
{
    /// <summary>A wave that is about to come.</summary>
    public ActionHooks<WaveRespawningEvent> RespawningWave => events.Actions.Of<WaveRespawningEvent>(DecisionKinds.Wave);
    /// <summary>The end of the round. Refused, it goes on.</summary>
    public ActionHooks<RoundEndingEvent> EndingRound => events.Actions.Of<RoundEndingEvent>(DecisionKinds.RoundEnd);
}

public sealed partial class CommunicationSubscriptions
{
    /// <summary>A CASSIE announcement that is about to start.</summary>
    public ActionHooks<AnnouncementPlayingEvent> PlayingAnnouncement => events.Actions.Of<AnnouncementPlayingEvent>(DecisionActions.Announcement);
}

public sealed partial class ScpSubscriptions
{
    public ActionHooks<Scp914KnobChangingEvent> Scp914ChangingKnob => events.Actions.Of<Scp914KnobChangingEvent>(DecisionActions.Scp914Knob);
    public ActionHooks<Scp914ActivatingEvent> Scp914Activating => events.Actions.Of<Scp914ActivatingEvent>(DecisionActions.Scp914Start);
    public ActionHooks<Scp049AttackingEvent> Scp049Attacking => events.Actions.Of<Scp049AttackingEvent>(DecisionActions.Scp049Attack);
    public ActionHooks<PlayerTargetEvent> Scp049UsingSense => events.Actions.Of<PlayerTargetEvent>(DecisionActions.Scp049Sense);
    public ActionHooks<PlayerActionEvent> Scp049UsingCall => events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp049Call);
    public ActionHooks<Scp079RoomEvent> Scp079ChangingCamera => events.Actions.Of<Scp079RoomEvent>(DecisionActions.Scp079Camera);
    public ActionHooks<Scp079RoomEvent> Scp079BlackingOutRoom => events.Actions.Of<Scp079RoomEvent>(DecisionActions.Scp079BlackoutRoom);
    public ActionHooks<Scp079ZoneBlackoutEvent> Scp079BlackingOutZone => events.Actions.Of<Scp079ZoneBlackoutEvent>(DecisionActions.Scp079BlackoutZone);
    public ActionHooks<Scp079RoomEvent> Scp079LockingDownRoom => events.Actions.Of<Scp079RoomEvent>(DecisionActions.Scp079Lockdown);
    public ActionHooks<PlayerDoorEvent> Scp079LockingDoor => events.Actions.Of<PlayerDoorEvent>(DecisionActions.Scp079LockDoor);
    public ActionHooks<PlayerDoorEvent> Scp079UnlockingDoor => events.Actions.Of<PlayerDoorEvent>(DecisionActions.Scp079UnlockDoor);
    public ActionHooks<PlayerPlaceEvent> Scp079UsingTesla => events.Actions.Of<PlayerPlaceEvent>(DecisionActions.Scp079Tesla);
    public ActionHooks<Scp096TargetAddingEvent> Scp096AddingTarget => events.Actions.Of<Scp096TargetAddingEvent>(DecisionKinds.Scp096Target);
    public ActionHooks<PlayerActionEvent> Scp096Charging => events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp096Charge);
    public ActionHooks<PlayerDoorEvent> Scp096PryingGate => events.Actions.Of<PlayerDoorEvent>(DecisionActions.Scp096PryGate);
    public ActionHooks<PlayerActionEvent> Scp096TryingNotToCry => events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp096TryNotToCry);
    public ActionHooks<PlayerTargetEvent> Scp106Attacking => events.Actions.Of<PlayerTargetEvent>(DecisionActions.Scp106Attack);
    public ActionHooks<PlayerToggleEvent> Scp106ChangingStalk => events.Actions.Of<PlayerToggleEvent>(DecisionActions.Scp106Stalk);
    public ActionHooks<PlayerPlaceEvent> Scp106UsingAtlas => events.Actions.Of<PlayerPlaceEvent>(DecisionActions.Scp106Atlas);
    /// <summary>A player whom SCP-106 takes to its pocket dimension.</summary>
    public ActionHooks<PlayerActionEvent> EnteringPocketDimension => events.Actions.Of<PlayerActionEvent>(DecisionKinds.Pocket);
    public ActionHooks<PlayerToggleEvent> Scp173ChangingBreakneck => events.Actions.Of<PlayerToggleEvent>(DecisionActions.Scp173Breakneck);
    public ActionHooks<PlayerActionEvent> Scp173CreatingTantrum => events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp173Tantrum);
    public ActionHooks<PlayerTargetEvent> Scp173Snapping => events.Actions.Of<PlayerTargetEvent>(DecisionActions.Scp173Snap);
    public ActionHooks<PlayerPlaceEvent> Scp173Teleporting => events.Actions.Of<PlayerPlaceEvent>(DecisionActions.Scp173Teleport);
    public ActionHooks<PlayerTargetEvent> Scp939Attacking => events.Actions.Of<PlayerTargetEvent>(DecisionActions.Scp939Attack);
    public ActionHooks<PlayerActionEvent> Scp939Lunging => events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp939Lunge);
    public ActionHooks<PlayerActionEvent> Scp939CreatingCloud => events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp939Cloud);
    public ActionHooks<PlayerActionEvent> Scp3114Disguising => events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp3114Disguise);
    public ActionHooks<PlayerActionEvent> Scp3114Revealing => events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp3114Reveal);
    public ActionHooks<PlayerTargetEvent> Scp3114Strangling => events.Actions.Of<PlayerTargetEvent>(DecisionActions.Scp3114Strangle);
    public ActionHooks<Scp3114DancingEvent> Scp3114Dancing => events.Actions.Of<Scp3114DancingEvent>(DecisionActions.Scp3114Dance);
}
