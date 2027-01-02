namespace SLForge.SDK.Events;

// Names as in LabAPI. "-ing" runs before it happens and may refuse or change it. The game is often busy then, so only use
// what the event holds. "-ed" runs soon after, when no plugin has refused it and the game can be used.

public sealed partial class PlayerSubscriptions
{
    /// <summary>Someone who has connected and is about to get in. A handler can make them wait, with a text on their
    /// screen. While there is one, people can connect to a full server too, and then get in as slots become free.</summary>
    public IDisposable Authenticating(Action<PlayerAuthenticatingEvent> handler, int priority = 0) =>
        events.Newcomers.Subscribe(handler, priority);

    /// <summary>A player who has no health left. Refused, they stay alive. See <see cref="Died"/>.</summary>
    public IDisposable Dying(Action<PlayerDyingEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerDyingEvent>(DecisionKinds.Dying).Before(handler, priority);

    /// <summary>A player in the escape zone. See <see cref="Escaped"/>.</summary>
    public IDisposable Escaping(Action<PlayerEscapingEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerEscapingEvent>(DecisionKinds.Escape).Before(handler, priority);

    /// <summary>A player who cuffs another one.</summary>
    public IDisposable Cuffing(Action<PlayerTargetEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerTargetEvent>(DecisionKinds.Cuff, true).Before(handler, priority);
    public IDisposable Cuffed(Action<PlayerTargetEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerTargetEvent>(DecisionKinds.Cuff, true).After(handler, priority);

    /// <summary>A player who frees another one.</summary>
    public IDisposable Uncuffing(Action<PlayerTargetEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerTargetEvent>(DecisionKinds.Cuff, false).Before(handler, priority);
    public IDisposable Uncuffed(Action<PlayerTargetEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerTargetEvent>(DecisionKinds.Cuff, false).After(handler, priority);

    /// <summary>Where a player starts with a new role.</summary>
    public IDisposable Spawning(Action<PlayerSpawningEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerSpawningEvent>(DecisionActions.Spawn).Before(handler, priority);
    public IDisposable Spawned(Action<PlayerSpawningEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerSpawningEvent>(DecisionActions.Spawn).After(handler, priority);

    /// <summary>The items and ammo of a new role.</summary>
    public IDisposable ReceivingLoadout(Action<LoadoutReceivingEvent> handler, int priority = 0) =>
        events.Actions.Of<LoadoutReceivingEvent>(DecisionActions.Loadout).Before(handler, priority);
    public IDisposable ReceivedLoadout(Action<LoadoutReceivingEvent> handler, int priority = 0) =>
        events.Actions.Of<LoadoutReceivingEvent>(DecisionActions.Loadout).After(handler, priority);

    /// <summary>Turning noclip on or off.</summary>
    public IDisposable TogglingNoclip(Action<PlayerToggleEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerToggleEvent>(DecisionActions.Noclip).Before(handler, priority);
    public IDisposable ToggledNoclip(Action<PlayerToggleEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerToggleEvent>(DecisionActions.Noclip).After(handler, priority);

    public IDisposable Kicking(Action<PlayerKickingEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerKickingEvent>(DecisionActions.Kick).Before(handler, priority);
    public IDisposable Kicked(Action<PlayerKickingEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerKickingEvent>(DecisionActions.Kick).After(handler, priority);

    public IDisposable Banning(Action<PlayerBanningEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerBanningEvent>(DecisionActions.Ban).Before(handler, priority);
    public IDisposable Banned(Action<PlayerBanningEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerBanningEvent>(DecisionActions.Ban).After(handler, priority);

    /// <summary>A mute, or its end.</summary>
    public IDisposable Muting(Action<PlayerMutingEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerMutingEvent>(DecisionActions.Mute).Before(handler, priority);
    public IDisposable Muted(Action<PlayerMutingEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerMutingEvent>(DecisionActions.Mute).After(handler, priority);

    /// <summary>A report to the staff of this server.</summary>
    public IDisposable ReportingPlayer(Action<PlayerReportingEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerReportingEvent>(DecisionActions.ReportPlayer).Before(handler, priority);
    public IDisposable ReportedPlayer(Action<PlayerReportingEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerReportingEvent>(DecisionActions.ReportPlayer).After(handler, priority);

    /// <summary>A report to Northwood.</summary>
    public IDisposable ReportingCheater(Action<PlayerReportingEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerReportingEvent>(DecisionActions.ReportCheater).Before(handler, priority);
    public IDisposable ReportedCheater(Action<PlayerReportingEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerReportingEvent>(DecisionActions.ReportCheater).After(handler, priority);
}

public sealed partial class EffectSubscriptions
{
    /// <summary>An effect that starts, changes or ends.</summary>
    public IDisposable UpdatingEffect(Action<EffectChangingEvent> handler, int priority = 0) =>
        events.Actions.Of<EffectChangingEvent>(DecisionKinds.Effects).Before(handler, priority);
    public IDisposable UpdatedEffect(Action<EffectChangingEvent> handler, int priority = 0) =>
        events.Actions.Of<EffectChangingEvent>(DecisionKinds.Effects).After(handler, priority);
}

public sealed partial class InventorySubscriptions
{
    /// <summary>Starting to use the held item.</summary>
    public IDisposable UsingItem(Action<ItemUsingEvent> handler, int priority = 0) =>
        events.Actions.Of<ItemUsingEvent>(DecisionKinds.UseItem).Before(handler, priority);
    /// <summary>The use has finished. The same as <see cref="ItemUseCompleted"/>.</summary>
    public IDisposable UsedItem(Action<ItemUseCompletedEvent> handler, int priority = 0) => ItemUseCompleted(handler, priority);

    public IDisposable FlippingCoin(Action<ItemUsingEvent> handler, int priority = 0) =>
        events.Actions.Of<ItemUsingEvent>(DecisionKinds.Coin).Before(handler, priority);
    public IDisposable FlippedCoin(Action<ItemUsingEvent> handler, int priority = 0) =>
        events.Actions.Of<ItemUsingEvent>(DecisionKinds.Coin).After(handler, priority);

    public IDisposable DroppingItem(Action<ItemDroppingEvent> handler, int priority = 0) =>
        events.Actions.Of<ItemDroppingEvent>(DecisionKinds.DropItem).Before(handler, priority);
    public IDisposable DroppedItem(Action<ItemDroppingEvent> handler, int priority = 0) =>
        events.Actions.Of<ItemDroppingEvent>(DecisionKinds.DropItem).After(handler, priority);

    /// <summary>Taking another item in hand, or none.</summary>
    public IDisposable ChangingItem(Action<ItemChangingEvent> handler, int priority = 0) =>
        events.Actions.Of<ItemChangingEvent>(DecisionKinds.ChangeItem).Before(handler, priority);
    public IDisposable ChangedItem(Action<ItemChangingEvent> handler, int priority = 0) =>
        events.Actions.Of<ItemChangingEvent>(DecisionKinds.ChangeItem).After(handler, priority);

    /// <summary>Starting to pick something up.</summary>
    public IDisposable SearchingPickup(Action<PickupActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PickupActionEvent>(DecisionActions.Search).Before(handler, priority);

    /// <summary>Picking up an item, but not armor, ammo or candies.</summary>
    public IDisposable PickingUpItem(Action<PickupActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PickupActionEvent>(DecisionKinds.PickUp).Before(handler, priority);
    public IDisposable PickedUpItem(Action<PickupActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PickupActionEvent>(DecisionKinds.PickUp).After(handler, priority);

    public IDisposable PickingUpAmmo(Action<AmmoPickingUpEvent> handler, int priority = 0) =>
        events.Actions.Of<AmmoPickingUpEvent>(DecisionActions.PickUpAmmo).Before(handler, priority);
    public IDisposable PickedUpAmmo(Action<AmmoPickingUpEvent> handler, int priority = 0) =>
        events.Actions.Of<AmmoPickingUpEvent>(DecisionActions.PickUpAmmo).After(handler, priority);

    public IDisposable PickingUpArmor(Action<PickupActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PickupActionEvent>(DecisionActions.PickUpArmor).Before(handler, priority);
    public IDisposable PickedUpArmor(Action<PickupActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PickupActionEvent>(DecisionActions.PickUpArmor).After(handler, priority);

    /// <summary>Picking up a bag of candies.</summary>
    public IDisposable PickingUpScp330(Action<PickupActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PickupActionEvent>(DecisionActions.PickUpCandy).Before(handler, priority);
    public IDisposable PickedUpScp330(Action<PickupActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PickupActionEvent>(DecisionActions.PickUpCandy).After(handler, priority);

    /// <summary>Taking a candy from the bowl.</summary>
    public IDisposable InteractingScp330(Action<CandyTakingEvent> handler, int priority = 0) =>
        events.Actions.Of<CandyTakingEvent>(DecisionKinds.Candy).Before(handler, priority);
    public IDisposable InteractedScp330(Action<CandyTakingEvent> handler, int priority = 0) =>
        events.Actions.Of<CandyTakingEvent>(DecisionKinds.Candy).After(handler, priority);

    public IDisposable DroppingAmmo(Action<AmmoDroppingEvent> handler, int priority = 0) =>
        events.Actions.Of<AmmoDroppingEvent>(DecisionActions.DropAmmo).Before(handler, priority);
    /// <summary>Ammo that lies on the ground now, with its pickup.</summary>
    public IDisposable DroppedAmmo(Action<AmmoDroppedEvent> handler, int priority = 0) =>
        events.Actions.Of<AmmoDroppedEvent>(DecisionActions.DroppedAmmo).After(handler, priority);

    /// <summary>Throwing a grenade or the like.</summary>
    public IDisposable ThrowingProjectile(Action<ProjectileThrowingEvent> handler, int priority = 0) =>
        events.Actions.Of<ProjectileThrowingEvent>(DecisionKinds.Throw).Before(handler, priority);
    public IDisposable ThrewProjectile(Action<ProjectileThrowingEvent> handler, int priority = 0) =>
        events.Actions.Of<ProjectileThrowingEvent>(DecisionKinds.Throw).After(handler, priority);

    public IDisposable ProjectileExploding(Action<ProjectileExplodingEvent> handler, int priority = 0) =>
        events.Actions.Of<ProjectileExplodingEvent>(DecisionKinds.Explode).Before(handler, priority);
    public IDisposable ProjectileExploded(Action<ProjectileExplodingEvent> handler, int priority = 0) =>
        events.Actions.Of<ProjectileExplodingEvent>(DecisionKinds.Explode).After(handler, priority);

    public IDisposable TogglingRadio(Action<ItemTogglingEvent> handler, int priority = 0) =>
        events.Actions.Of<ItemTogglingEvent>(DecisionActions.ToggleRadio).Before(handler, priority);
    public IDisposable ToggledRadio(Action<ItemTogglingEvent> handler, int priority = 0) =>
        events.Actions.Of<ItemTogglingEvent>(DecisionActions.ToggleRadio).After(handler, priority);

    public IDisposable ChangingRadioRange(Action<RadioRangeChangingEvent> handler, int priority = 0) =>
        events.Actions.Of<RadioRangeChangingEvent>(DecisionActions.RadioRange).Before(handler, priority);
    public IDisposable ChangedRadioRange(Action<RadioRangeChangingEvent> handler, int priority = 0) =>
        events.Actions.Of<RadioRangeChangingEvent>(DecisionActions.RadioRange).After(handler, priority);

    public IDisposable TogglingFlashlight(Action<LightTogglingEvent> handler, int priority = 0) =>
        events.Actions.Of<LightTogglingEvent>(DecisionActions.ToggleLight).Before(handler, priority);
    public IDisposable ToggledFlashlight(Action<LightTogglingEvent> handler, int priority = 0) =>
        events.Actions.Of<LightTogglingEvent>(DecisionActions.ToggleLight).After(handler, priority);
}

public sealed partial class FirearmSubscriptions
{
    /// <summary>A shot, when the weapon is ready.</summary>
    public IDisposable ShootingWeapon(Action<FirearmActionEvent> handler, int priority = 0) =>
        events.Actions.Of<FirearmActionEvent>(DecisionKinds.Shoot).Before(handler, priority);
    public IDisposable ShotWeapon(Action<FirearmActionEvent> handler, int priority = 0) =>
        events.Actions.Of<FirearmActionEvent>(DecisionKinds.Shoot).After(handler, priority);

    /// <summary>A shot without ammo.</summary>
    public IDisposable DryFiringWeapon(Action<FirearmActionEvent> handler, int priority = 0) =>
        events.Actions.Of<FirearmActionEvent>(DecisionActions.DryFire).Before(handler, priority);
    public IDisposable DryFiredWeapon(Action<FirearmActionEvent> handler, int priority = 0) =>
        events.Actions.Of<FirearmActionEvent>(DecisionActions.DryFire).After(handler, priority);

    /// <summary>Starting to reload.</summary>
    public IDisposable ReloadingWeapon(Action<FirearmActionEvent> handler, int priority = 0) =>
        events.Actions.Of<FirearmActionEvent>(DecisionKinds.Reload, false).Before(handler, priority);
    /// <summary>The reload has finished. The same as <see cref="ReloadCompleted"/>.</summary>
    public IDisposable ReloadedWeapon(Action<ReloadCompletedEvent> handler, int priority = 0) => ReloadCompleted(handler, priority);

    /// <summary>Starting to unload.</summary>
    public IDisposable UnloadingWeapon(Action<FirearmActionEvent> handler, int priority = 0) =>
        events.Actions.Of<FirearmActionEvent>(DecisionKinds.Reload, true).Before(handler, priority);

    public IDisposable TogglingWeaponFlashlight(Action<LightTogglingEvent> handler, int priority = 0) =>
        events.Actions.Of<LightTogglingEvent>(DecisionActions.ToggleWeaponLight).Before(handler, priority);
    public IDisposable ToggledWeaponFlashlight(Action<LightTogglingEvent> handler, int priority = 0) =>
        events.Actions.Of<LightTogglingEvent>(DecisionActions.ToggleWeaponLight).After(handler, priority);

    public IDisposable ChangingAttachments(Action<AttachmentsChangingEvent> handler, int priority = 0) =>
        events.Actions.Of<AttachmentsChangingEvent>(DecisionActions.Attachments).Before(handler, priority);
    public IDisposable ChangedAttachments(Action<AttachmentsChangingEvent> handler, int priority = 0) =>
        events.Actions.Of<AttachmentsChangingEvent>(DecisionActions.Attachments).After(handler, priority);
}

public sealed partial class FacilitySubscriptions
{
    public IDisposable InteractingDoor(Action<DoorInteractingEvent> handler, int priority = 0) =>
        events.Actions.Of<DoorInteractingEvent>(DecisionKinds.Door).Before(handler, priority);
    public IDisposable InteractedDoor(Action<DoorInteractingEvent> handler, int priority = 0) =>
        events.Actions.Of<DoorInteractingEvent>(DecisionKinds.Door).After(handler, priority);

    public IDisposable InteractingLocker(Action<LockerInteractingEvent> handler, int priority = 0) =>
        events.Actions.Of<LockerInteractingEvent>(DecisionKinds.Locker).Before(handler, priority);
    public IDisposable InteractedLocker(Action<LockerInteractingEvent> handler, int priority = 0) =>
        events.Actions.Of<LockerInteractingEvent>(DecisionKinds.Locker).After(handler, priority);

    public IDisposable InteractingElevator(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionActions.Elevator).Before(handler, priority);
    public IDisposable InteractedElevator(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionActions.Elevator).After(handler, priority);

    public IDisposable UnlockingGenerator(Action<GeneratorUnlockingEvent> handler, int priority = 0) =>
        events.Actions.Of<GeneratorUnlockingEvent>(DecisionKinds.Generator).Before(handler, priority);
    public IDisposable UnlockedGenerator(Action<GeneratorUnlockingEvent> handler, int priority = 0) =>
        events.Actions.Of<GeneratorUnlockingEvent>(DecisionKinds.Generator).After(handler, priority);

    /// <summary>The door or the switch of a generator.</summary>
    public IDisposable InteractingGenerator(Action<GeneratorInteractingEvent> handler, int priority = 0) =>
        events.Actions.Of<GeneratorInteractingEvent>(DecisionActions.Generator).Before(handler, priority);
    public IDisposable InteractedGenerator(Action<GeneratorInteractingEvent> handler, int priority = 0) =>
        events.Actions.Of<GeneratorInteractingEvent>(DecisionActions.Generator).After(handler, priority);

    /// <summary>The cover of the button that starts the Alpha Warhead.</summary>
    public IDisposable UnlockingWarheadButton(Action<WarheadButtonUnlockingEvent> handler, int priority = 0) =>
        events.Actions.Of<WarheadButtonUnlockingEvent>(DecisionKinds.WarheadButton).Before(handler, priority);
    public IDisposable UnlockedWarheadButton(Action<WarheadButtonUnlockingEvent> handler, int priority = 0) =>
        events.Actions.Of<WarheadButtonUnlockingEvent>(DecisionKinds.WarheadButton).After(handler, priority);

    public IDisposable InteractingWarheadLever(Action<WarheadLeverSwitchingEvent> handler, int priority = 0) =>
        events.Actions.Of<WarheadLeverSwitchingEvent>(DecisionActions.WarheadLever).Before(handler, priority);
    public IDisposable InteractedWarheadLever(Action<WarheadLeverSwitchingEvent> handler, int priority = 0) =>
        events.Actions.Of<WarheadLeverSwitchingEvent>(DecisionActions.WarheadLever).After(handler, priority);

    public IDisposable StartingWarhead(Action<WarheadStartingEvent> handler, int priority = 0) =>
        events.Actions.Of<WarheadStartingEvent>(DecisionKinds.WarheadStart).Before(handler, priority);
    public IDisposable StartedWarhead(Action<WarheadStartingEvent> handler, int priority = 0) =>
        events.Actions.Of<WarheadStartingEvent>(DecisionKinds.WarheadStart).After(handler, priority);

    public IDisposable StoppingWarhead(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionKinds.WarheadStop).Before(handler, priority);
    public IDisposable StoppedWarhead(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionKinds.WarheadStop).After(handler, priority);

    public IDisposable TriggeringTesla(Action<TeslaTriggeringEvent> handler, int priority = 0) =>
        events.Actions.Of<TeslaTriggeringEvent>(DecisionKinds.Tesla).Before(handler, priority);
    public IDisposable TriggeredTesla(Action<TeslaTriggeringEvent> handler, int priority = 0) =>
        events.Actions.Of<TeslaTriggeringEvent>(DecisionKinds.Tesla).After(handler, priority);
}

public sealed partial class ServerSubscriptions
{
    /// <summary>Soon after ranks or permissions were changed, by a command, a plugin or the server of another port. See
    /// <see cref="Plugin.Permissions"/>.</summary>
    public IDisposable PermissionsChanged(Action<PermissionsChangedEvent> handler, int priority = 0) =>
        events.PermissionNews.Subscribe(handler, priority);

    /// <summary>A respawn wave.</summary>
    public IDisposable WaveRespawning(Action<WaveRespawningEvent> handler, int priority = 0) =>
        events.Actions.Of<WaveRespawningEvent>(DecisionKinds.Wave).Before(handler, priority);
    public IDisposable WaveRespawned(Action<WaveRespawningEvent> handler, int priority = 0) =>
        events.Actions.Of<WaveRespawningEvent>(DecisionKinds.Wave).After(handler, priority);

    /// <summary>The end of the round. Refused, it goes on. See <see cref="RoundEnded"/>.</summary>
    public IDisposable RoundEnding(Action<RoundEndingEvent> handler, int priority = 0) =>
        events.Actions.Of<RoundEndingEvent>(DecisionKinds.RoundEnd).Before(handler, priority);

    /// <summary>A command that somebody has typed, also one that does not exist.</summary>
    public IDisposable ExecutingCommand(Action<CommandExecutingEvent> handler, int priority = 0) =>
        events.Actions.Of<CommandExecutingEvent>(DecisionActions.Command).Before(handler, priority);
    /// <summary>A command has run, with its answer.</summary>
    public IDisposable ExecutedCommand(Action<CommandExecutedEvent> handler, int priority = 0) =>
        events.Actions.Of<CommandExecutedEvent>(DecisionActions.CommandDone).After(handler, priority);

    /// <summary>A ban for a user id or an address that has none.</summary>
    public IDisposable IssuingBan(Action<BanIssuingEvent> handler, int priority = 0) =>
        events.Actions.Of<BanIssuingEvent>(DecisionActions.BanIssue).Before(handler, priority);
    public IDisposable IssuedBan(Action<BanIssuingEvent> handler, int priority = 0) =>
        events.Actions.Of<BanIssuingEvent>(DecisionActions.BanIssue).After(handler, priority);

    /// <summary>A ban in place of an older one.</summary>
    public IDisposable UpdatingBan(Action<BanUpdatingEvent> handler, int priority = 0) =>
        events.Actions.Of<BanUpdatingEvent>(DecisionActions.BanUpdate).Before(handler, priority);
    public IDisposable UpdatedBan(Action<BanUpdatingEvent> handler, int priority = 0) =>
        events.Actions.Of<BanUpdatingEvent>(DecisionActions.BanUpdate).After(handler, priority);

    /// <summary>The end of a ban before its time.</summary>
    public IDisposable RevokingBan(Action<BanRevokingEvent> handler, int priority = 0) =>
        events.Actions.Of<BanRevokingEvent>(DecisionActions.BanRevoke).Before(handler, priority);
    public IDisposable RevokedBan(Action<BanRevokingEvent> handler, int priority = 0) =>
        events.Actions.Of<BanRevokingEvent>(DecisionActions.BanRevoke).After(handler, priority);

    /// <summary>What brings the next wave closer, such as a kill or an escape.</summary>
    public IDisposable CompletingObjective(Action<ObjectiveCompletingEvent> handler, int priority = 0) =>
        events.Actions.Of<ObjectiveCompletingEvent>(DecisionActions.Objective).Before(handler, priority);
    public IDisposable CompletedObjective(Action<ObjectiveCompletingEvent> handler, int priority = 0) =>
        events.Actions.Of<ObjectiveCompletingEvent>(DecisionActions.Objective).After(handler, priority);

    /// <summary>The influence of a faction.</summary>
    public IDisposable ChangingInfluence(Action<InfluenceChangingEvent> handler, int priority = 0) =>
        events.Actions.Of<InfluenceChangingEvent>(DecisionActions.Influence).Before(handler, priority);
    public IDisposable ChangedInfluence(Action<InfluenceChangingEvent> handler, int priority = 0) =>
        events.Actions.Of<InfluenceChangingEvent>(DecisionActions.Influence).After(handler, priority);

    /// <summary>Enough influence for another wave.</summary>
    public IDisposable ReachingMilestone(Action<MilestoneReachingEvent> handler, int priority = 0) =>
        events.Actions.Of<MilestoneReachingEvent>(DecisionActions.Milestone).Before(handler, priority);
    public IDisposable ReachedMilestone(Action<MilestoneReachingEvent> handler, int priority = 0) =>
        events.Actions.Of<MilestoneReachingEvent>(DecisionActions.Milestone).After(handler, priority);
}

public sealed partial class CommunicationSubscriptions
{
    /// <summary>A CASSIE announcement that starts.</summary>
    public IDisposable PlayingAnnouncement(Action<AnnouncementPlayingEvent> handler, int priority = 0) =>
        events.Actions.Of<AnnouncementPlayingEvent>(DecisionActions.Announcement).Before(handler, priority);
    public IDisposable PlayedAnnouncement(Action<AnnouncementPlayingEvent> handler, int priority = 0) =>
        events.Actions.Of<AnnouncementPlayingEvent>(DecisionActions.Announcement).After(handler, priority);

    /// <summary>A message in the chat of the staff.</summary>
    public IDisposable SendingAdminChat(Action<AdminChatSendingEvent> handler, int priority = 0) =>
        events.Actions.Of<AdminChatSendingEvent>(DecisionActions.AdminChat).Before(handler, priority);
    public IDisposable SentAdminChat(Action<AdminChatSendingEvent> handler, int priority = 0) =>
        events.Actions.Of<AdminChatSendingEvent>(DecisionActions.AdminChat).After(handler, priority);

    /// <summary>A player speaks, up to 50 times a second. Answer fast. See <see cref="VoiceStartedTransmitting"/>.</summary>
    public IDisposable SendingVoice(Action<VoiceSendingEvent> handler, int priority = 0) =>
        events.Actions.Of<VoiceSendingEvent>(DecisionActions.Voice).Before(handler, priority);

    /// <summary>The same once more for every listener, also those who would not hear it.</summary>
    public IDisposable ReceivingVoice(Action<VoiceReceivingEvent> handler, int priority = 0) =>
        events.Actions.Of<VoiceReceivingEvent>(DecisionActions.VoiceHeard).Before(handler, priority);
}

public sealed partial class ScpSubscriptions
{
    /// <summary>See <see cref="Scp914KnobChanged"/>.</summary>
    public IDisposable Scp914KnobChanging(Action<Scp914KnobChangingEvent> handler, int priority = 0) =>
        events.Actions.Of<Scp914KnobChangingEvent>(DecisionActions.Scp914Knob).Before(handler, priority);

    /// <summary>See <see cref="Scp914Activated"/>.</summary>
    public IDisposable Scp914Activating(Action<Scp914ActivatingEvent> handler, int priority = 0) =>
        events.Actions.Of<Scp914ActivatingEvent>(DecisionActions.Scp914Start).Before(handler, priority);

    public IDisposable Scp049Attacking(Action<Scp049AttackingEvent> handler, int priority = 0) =>
        events.Actions.Of<Scp049AttackingEvent>(DecisionActions.Scp049Attack).Before(handler, priority);
    public IDisposable Scp049Attacked(Action<Scp049AttackingEvent> handler, int priority = 0) =>
        events.Actions.Of<Scp049AttackingEvent>(DecisionActions.Scp049Attack).After(handler, priority);

    public IDisposable Scp049UsingSense(Action<PlayerTargetEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerTargetEvent>(DecisionActions.Scp049Sense).Before(handler, priority);
    public IDisposable Scp049UsedSense(Action<PlayerTargetEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerTargetEvent>(DecisionActions.Scp049Sense).After(handler, priority);

    public IDisposable Scp049UsingDoctorsCall(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp049Call).Before(handler, priority);
    public IDisposable Scp049UsedDoctorsCall(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp049Call).After(handler, priority);

    public IDisposable Scp079ChangingCamera(Action<Scp079RoomEvent> handler, int priority = 0) =>
        events.Actions.Of<Scp079RoomEvent>(DecisionActions.Scp079Camera).Before(handler, priority);
    public IDisposable Scp079ChangedCamera(Action<Scp079RoomEvent> handler, int priority = 0) =>
        events.Actions.Of<Scp079RoomEvent>(DecisionActions.Scp079Camera).After(handler, priority);

    public IDisposable Scp079BlackingOutRoom(Action<Scp079RoomEvent> handler, int priority = 0) =>
        events.Actions.Of<Scp079RoomEvent>(DecisionActions.Scp079BlackoutRoom).Before(handler, priority);
    public IDisposable Scp079BlackedOutRoom(Action<Scp079RoomEvent> handler, int priority = 0) =>
        events.Actions.Of<Scp079RoomEvent>(DecisionActions.Scp079BlackoutRoom).After(handler, priority);

    public IDisposable Scp079BlackingOutZone(Action<Scp079ZoneBlackoutEvent> handler, int priority = 0) =>
        events.Actions.Of<Scp079ZoneBlackoutEvent>(DecisionActions.Scp079BlackoutZone).Before(handler, priority);
    public IDisposable Scp079BlackedOutZone(Action<Scp079ZoneBlackoutEvent> handler, int priority = 0) =>
        events.Actions.Of<Scp079ZoneBlackoutEvent>(DecisionActions.Scp079BlackoutZone).After(handler, priority);

    public IDisposable Scp079LockingDownRoom(Action<Scp079RoomEvent> handler, int priority = 0) =>
        events.Actions.Of<Scp079RoomEvent>(DecisionActions.Scp079Lockdown).Before(handler, priority);
    public IDisposable Scp079LockedDownRoom(Action<Scp079RoomEvent> handler, int priority = 0) =>
        events.Actions.Of<Scp079RoomEvent>(DecisionActions.Scp079Lockdown).After(handler, priority);

    public IDisposable Scp079LockingDoor(Action<PlayerDoorEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerDoorEvent>(DecisionActions.Scp079LockDoor).Before(handler, priority);
    public IDisposable Scp079LockedDoor(Action<PlayerDoorEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerDoorEvent>(DecisionActions.Scp079LockDoor).After(handler, priority);

    public IDisposable Scp079UnlockingDoor(Action<PlayerDoorEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerDoorEvent>(DecisionActions.Scp079UnlockDoor).Before(handler, priority);
    public IDisposable Scp079UnlockedDoor(Action<PlayerDoorEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerDoorEvent>(DecisionActions.Scp079UnlockDoor).After(handler, priority);

    public IDisposable Scp079UsingTesla(Action<PlayerPlaceEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerPlaceEvent>(DecisionActions.Scp079Tesla).Before(handler, priority);
    public IDisposable Scp079UsedTesla(Action<PlayerPlaceEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerPlaceEvent>(DecisionActions.Scp079Tesla).After(handler, priority);

    public IDisposable Scp096Charging(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp096Charge).Before(handler, priority);
    public IDisposable Scp096Charged(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp096Charge).After(handler, priority);

    public IDisposable Scp096PryingGate(Action<PlayerDoorEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerDoorEvent>(DecisionActions.Scp096PryGate).Before(handler, priority);
    public IDisposable Scp096PriedGate(Action<PlayerDoorEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerDoorEvent>(DecisionActions.Scp096PryGate).After(handler, priority);

    public IDisposable Scp096TryingNotToCry(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp096TryNotToCry).Before(handler, priority);
    public IDisposable Scp096TriedNotToCry(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp096TryNotToCry).After(handler, priority);

    public IDisposable Scp106Attacking(Action<PlayerTargetEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerTargetEvent>(DecisionActions.Scp106Attack).Before(handler, priority);
    public IDisposable Scp106Attacked(Action<PlayerTargetEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerTargetEvent>(DecisionActions.Scp106Attack).After(handler, priority);

    public IDisposable Scp106ChangingStalkMode(Action<PlayerToggleEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerToggleEvent>(DecisionActions.Scp106Stalk).Before(handler, priority);
    public IDisposable Scp106ChangedStalkMode(Action<PlayerToggleEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerToggleEvent>(DecisionActions.Scp106Stalk).After(handler, priority);

    public IDisposable Scp106UsingHunterAtlas(Action<PlayerPlaceEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerPlaceEvent>(DecisionActions.Scp106Atlas).Before(handler, priority);
    public IDisposable Scp106UsedHunterAtlas(Action<PlayerPlaceEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerPlaceEvent>(DecisionActions.Scp106Atlas).After(handler, priority);

    public IDisposable Scp173BreakneckSpeedChanging(Action<PlayerToggleEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerToggleEvent>(DecisionActions.Scp173Breakneck).Before(handler, priority);
    public IDisposable Scp173BreakneckSpeedChanged(Action<PlayerToggleEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerToggleEvent>(DecisionActions.Scp173Breakneck).After(handler, priority);

    public IDisposable Scp173CreatingTantrum(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp173Tantrum).Before(handler, priority);
    public IDisposable Scp173CreatedTantrum(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp173Tantrum).After(handler, priority);

    public IDisposable Scp173Snapping(Action<PlayerTargetEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerTargetEvent>(DecisionActions.Scp173Snap).Before(handler, priority);
    public IDisposable Scp173Snapped(Action<PlayerTargetEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerTargetEvent>(DecisionActions.Scp173Snap).After(handler, priority);

    public IDisposable Scp173Teleporting(Action<PlayerPlaceEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerPlaceEvent>(DecisionActions.Scp173Teleport).Before(handler, priority);
    public IDisposable Scp173Teleported(Action<PlayerPlaceEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerPlaceEvent>(DecisionActions.Scp173Teleport).After(handler, priority);

    public IDisposable Scp939Attacking(Action<PlayerTargetEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerTargetEvent>(DecisionActions.Scp939Attack).Before(handler, priority);
    public IDisposable Scp939Attacked(Action<PlayerTargetEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerTargetEvent>(DecisionActions.Scp939Attack).After(handler, priority);

    public IDisposable Scp939Lunging(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp939Lunge).Before(handler, priority);
    public IDisposable Scp939Lunged(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp939Lunge).After(handler, priority);

    public IDisposable Scp939CreatingAmnesticCloud(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp939Cloud).Before(handler, priority);
    public IDisposable Scp939CreatedAmnesticCloud(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp939Cloud).After(handler, priority);

    public IDisposable Scp3114Disguising(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp3114Disguise).Before(handler, priority);
    public IDisposable Scp3114Disguised(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp3114Disguise).After(handler, priority);

    public IDisposable Scp3114Revealing(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp3114Reveal).Before(handler, priority);
    public IDisposable Scp3114Revealed(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionActions.Scp3114Reveal).After(handler, priority);

    public IDisposable Scp3114StrangleStarting(Action<PlayerTargetEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerTargetEvent>(DecisionActions.Scp3114Strangle).Before(handler, priority);
    public IDisposable Scp3114StrangleStarted(Action<PlayerTargetEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerTargetEvent>(DecisionActions.Scp3114Strangle).After(handler, priority);

    public IDisposable Scp3114StartingDance(Action<Scp3114DancingEvent> handler, int priority = 0) =>
        events.Actions.Of<Scp3114DancingEvent>(DecisionActions.Scp3114Dance).Before(handler, priority);
    public IDisposable Scp3114StartedDance(Action<Scp3114DancingEvent> handler, int priority = 0) =>
        events.Actions.Of<Scp3114DancingEvent>(DecisionActions.Scp3114Dance).After(handler, priority);

    public IDisposable Scp096AddingTarget(Action<Scp096TargetAddingEvent> handler, int priority = 0) =>
        events.Actions.Of<Scp096TargetAddingEvent>(DecisionKinds.Scp096Target).Before(handler, priority);
    public IDisposable Scp096AddedTarget(Action<Scp096TargetAddingEvent> handler, int priority = 0) =>
        events.Actions.Of<Scp096TargetAddingEvent>(DecisionKinds.Scp096Target).After(handler, priority);

    /// <summary>A player whom SCP-106 takes to its pocket dimension.</summary>
    public IDisposable EnteringPocketDimension(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionKinds.Pocket).Before(handler, priority);
    public IDisposable EnteredPocketDimension(Action<PlayerActionEvent> handler, int priority = 0) =>
        events.Actions.Of<PlayerActionEvent>(DecisionKinds.Pocket).After(handler, priority);
}
