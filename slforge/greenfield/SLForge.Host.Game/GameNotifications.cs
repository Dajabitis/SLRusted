using System.Diagnostics;
using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Plugin;
using SLForge.SDK.Native;
using SLForge.Greenfield.Wire;

namespace SLForge.Host.Game;

public sealed partial class GameNotifications
{
    private readonly PluginManager<Plugin> plugins;
    private readonly Action<string, string, long> recordCost;
    private readonly Action<string, string, Exception> recordFailure;

    internal GameNotifications(PluginManager<Plugin> plugins, Action<string, string, long> recordCost,
        Action<string, string, Exception> recordFailure)
    {
        this.plugins = plugins;
        this.recordCost = recordCost;
        this.recordFailure = recordFailure;
    }

    internal void PlayerHealed(int connectionId, uint netId, int playerId, ulong incarnation, float amount, float healthAfter)
    {
        Deliver((connectionId, netId, playerId, incarnation, amount, healthAfter),
            static s => new PlayerHealedEvent(s.connectionId, s.netId, s.playerId, s.incarnation, s.amount, s.healthAfter),
            static plugin => plugin.HasHealedSubscribers,
            static (plugin, value) => plugin.DispatchHealedTyped(value),
            "player_healed", eager: true);
    }

    public void FirearmAdsChanged(PlayerIncarnationIdentity player, ushort serial, int itemType, bool aimed)
    {
        if (player.ConnectionId < 0 || !player.IsComplete) throw new ArgumentException("Firearm ADS requires a live player identity.", nameof(player));
        Deliver((player, serial, itemType, aimed),
            static state => new FirearmAdsChangedEvent(state.player, state.serial, state.itemType, state.aimed),
            static plugin => plugin.HasFirearmAdsSubscribers,
            static (plugin, value) => plugin.DispatchFirearmAdsChangedTyped(value),
            "firearm_ads_changed", eager: false);
    }

    internal void ItemPickedUp(PlayerIncarnationIdentity player, uint serial, ItemTypeId itemType, uint pickupNetId,
        bool fromLocker, ItemPickupSource source)
    {
        Deliver((player, serial, itemType, pickupNetId, fromLocker, source),
            static s => new ItemPickedUpEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation,
                s.serial, s.itemType, s.pickupNetId, s.fromLocker, s.source),
            static plugin => plugin.HasItemPickedUpSubscribers,
            static (plugin, value) => plugin.DispatchItemPickedUpTyped(value),
            "item_picked_up", eager: true);
    }

    internal void ItemDropped(PlayerIncarnationIdentity player, uint serial, ItemTypeId itemType,
        uint pickupNetId, ItemDropReason reason)
    {
        Deliver((player, serial, itemType, pickupNetId, reason),
            static s => new ItemDroppedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation,
                s.serial, s.itemType, s.pickupNetId, s.reason),
            static plugin => plugin.HasItemDroppedSubscribers,
            static (plugin, value) => plugin.DispatchItemDroppedTyped(value),
            "item_dropped", eager: false);
    }

    internal void GeneratorStarted(PlayerIncarnationIdentity player, uint generatorNetId)
    {
        Deliver((player, generatorNetId),
            static s => new GeneratorStartedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.generatorNetId, 1),
            static plugin => plugin.HasGeneratorStartedSubscribers,
            static (plugin, value) => plugin.DispatchGeneratorStartedTyped(value),
            "generator_started", eager: false);
    }

    internal void GeneratorEngaged(PlayerIncarnationIdentity? player, uint generatorNetId)
    {
        Deliver((player, generatorNetId),
            static s => new GeneratorEngagedEvent(s.generatorNetId, s.player),
            static plugin => plugin.HasGeneratorEngagedSubscribers,
            static (plugin, value) => plugin.DispatchGeneratorEngagedTyped(value),
            "generator_engaged", eager: false);
    }

    internal void GeneratorUnlocked(PlayerIncarnationIdentity player, uint generatorNetId)
    {
        Deliver((player, generatorNetId),
            static s => new GeneratorUnlockedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.generatorNetId),
            static plugin => plugin.HasGeneratorUnlockedSubscribers,
            static (plugin, value) => plugin.DispatchGeneratorUnlockedTyped(value),
            "generator_unlocked", eager: false);
    }

    internal void GeneratorDoorToggled(PlayerIncarnationIdentity player, uint generatorNetId, bool flag)
    {
        Deliver((player, generatorNetId, flag),
            static s => new GeneratorDoorToggledEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.generatorNetId, s.flag),
            static plugin => plugin.HasGeneratorDoorToggledSubscribers,
            static (plugin, value) => plugin.DispatchGeneratorDoorToggledTyped(value),
            "generator_door_toggled", eager: false);
    }

    internal void GeneratorActivationStopped(PlayerIncarnationIdentity player, uint generatorNetId, bool flag)
    {
        Deliver((player, generatorNetId, flag),
            static s => new GeneratorActivationStoppedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.generatorNetId, s.flag),
            static plugin => plugin.HasGeneratorActivationStoppedSubscribers,
            static (plugin, value) => plugin.DispatchGeneratorActivationStoppedTyped(value),
            "generator_activation_stopped", eager: false);
    }

    internal void DoorInteracted(PlayerIncarnationIdentity player, uint door_net_id, int collider_id, bool opened) =>
        Deliver((player, door_net_id, collider_id, opened),
            static s => new DoorInteractedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.door_net_id, s.collider_id, s.opened),
            static plugin => plugin.HasDoorInteractedSubscribers,
            static (plugin, value) => plugin.DispatchDoorInteractedTyped(value),
            "door_interacted", eager: false);

    internal void ElevatorUsed(PlayerIncarnationIdentity player, uint elevator_net_id, int collider_id) =>
        Deliver((player, elevator_net_id, collider_id),
            static s => new ElevatorUsedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.elevator_net_id, s.collider_id),
            static plugin => plugin.HasElevatorUsedSubscribers,
            static (plugin, value) => plugin.DispatchElevatorUsedTyped(value),
            "elevator_used", eager: false);

    internal void LockerToggled(PlayerIncarnationIdentity player, uint locker_net_id, uint chamber, int collider_id, bool opened) =>
        Deliver((player, locker_net_id, chamber, collider_id, opened),
            static s => new LockerToggledEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.locker_net_id, s.chamber, s.collider_id, s.opened),
            static plugin => plugin.HasLockerToggledSubscribers,
            static (plugin, value) => plugin.DispatchLockerToggledTyped(value),
            "locker_toggled", eager: false);

    // BeforeDamage is a synchronous decision, not a notification. Each interested
    // generation gets a fresh event staged from the previous accepted proposal.
    internal (double Damage, bool Cancelled) BeforeDamage(in BeforeDamageInput input, double damage, bool cancelled)
    {
        const string operation = "before_damage";
        using var active = plugins.EnterCallbacks();
        for (int i = 0, count = active.Count; i < count; i++)
        {
            ActivePlugin<Plugin> item = active[i];
            var plugin = item.Instance;
            if (!plugin.HasDamageSubscribers) continue;

            var args = BeforeDamageEvent.FromHost(input.Victim, input.VictimNetId, input.VictimPlayerId, input.VictimIncarnation,
                input.HasAttacker != 0 ? input.Attacker : null, input.AttackerNetId, input.AttackerPlayerId, input.AttackerIncarnation,
                damage, cancelled, (DamageKind)input.KindTag, (DamageTranslation)input.Translation,
                input.VictimRole, input.VictimIsScp != 0, input.VictimGodMode != 0);
            long started = Stopwatch.GetTimestamp();
            object? previous = SlForgeNative.SubscriptionTag;
            try
            {
                SlForgeNative.SubscriptionTag = item.Owner;
                plugin.DispatchDamageTyped(args); // The SDK restores each failed typed handler's own changes.

                // Preserve an untouched native value (including the -1 sentinel).
                // A committed veto remains sticky even if an amount is rejected.
                cancelled |= args.IsCancelled;
                if (!args.Damage.Equals(damage) &&
                    (!double.IsFinite(args.Damage) || args.Damage is < 0 or > BeforeDamageEvent.MaxDamage))
                    throw new ArgumentOutOfRangeException(nameof(args.Damage), "Invalid damage value.");
                damage = args.Damage;
            }
            catch (Exception error)
            {
                try { recordFailure(item.Owner.Id, operation, error); }
                catch (Exception) { /* Diagnostics cannot stop evaluation. */ }
            }
            finally
            {
                SlForgeNative.SubscriptionTag = previous;
                try { recordCost(item.Owner.Id, operation, started); }
                catch (Exception) { /* Timing is best effort. */ }
            }
        }
        return (damage, cancelled);
    }

    internal void PocketDimensionCaptured(PocketCapturePostV1 value) =>
        Deliver(value, static v => new PocketDimensionCapturedEvent(v.Victim.ConnectionId, v.Victim.NetId, v.Victim.PlayerId, v.Victim.Incarnation,
                v.Attacker.ConnectionId < 0 ? null : v.Attacker.ConnectionId,
                v.Attacker.NetId, v.Attacker.PlayerId, v.Attacker.Incarnation),
            static plugin => plugin.HasPocketDimensionCapturedSubscribers,
            static (plugin, payload) => plugin.DispatchPocketDimensionCapturedTyped(payload), "pocket_dimension_captured", eager: false);

    internal void PocketDimensionEscaped(PlayerIdentityV1 value) =>
        Deliver(value, static v => new PocketDimensionEscapedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation),
            static plugin => plugin.HasPocketDimensionEscapedSubscribers,
            static (plugin, payload) => plugin.DispatchPocketDimensionEscapedTyped(payload), "pocket_dimension_escaped", eager: false);

    internal void PocketDimensionFailed(PlayerIdentityV1 value) =>
        Deliver(value, static v => new PocketDimensionFailedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation),
            static plugin => plugin.HasPocketDimensionFailedSubscribers,
            static (plugin, payload) => plugin.DispatchPocketDimensionFailedTyped(payload), "pocket_dimension_failed", eager: false);

    internal void ConnectionOpened(ConnectionStateV1 value) =>
        Deliver(value, static row => new ConnectionEvent(row.ConnectionId),
            static plugin => plugin.HasConnectionOpenedSubscribers,
            static (plugin, payload) => plugin.DispatchConnectionOpenedTyped(payload), "connection_opened", eager: false);

    internal void ConnectionClosed(ConnectionStateV1 value) =>
        Deliver(value, static row => new ConnectionEvent(row.ConnectionId),
            static plugin => plugin.HasConnectionClosedSubscribers,
            static (plugin, payload) => plugin.DispatchConnectionClosedTyped(payload), "connection_closed", eager: false);

    internal void EffectStateChanged(StockEffectStateV1 value, string name) =>
        Deliver((value, name), static row =>
        {
            var v = row.value;
            return new EffectStateChangedEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId, v.Actor.Incarnation,
                row.name, (byte)v.Intensity, v.Enabled != 0);
        }, static plugin => plugin.HasEffectSubscribers,
            static (plugin, payload) => plugin.DispatchEffectTyped(payload), "effect_changed", eager: false);

    internal void CustomEffectApplied(CustomEffectPostV1 value, string type) =>
        Deliver((value, type), static row =>
        {
            var v = row.value;
            return new CustomEffectAppliedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation,
                row.type, v.InstanceGeneration, v.Intensity, v.Remaining);
        }, static plugin => plugin.HasCustomEffectAppliedSubscribers,
            static (plugin, payload) => plugin.DispatchCustomEffectAppliedTyped(payload), "custom_effect_applied", eager: false);

    internal void CustomEffectRemoved(CustomEffectPostV1 value, string type) =>
        Deliver((value, type), static row =>
        {
            var v = row.value;
            return new CustomEffectRemovedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation,
                row.type, v.InstanceGeneration, (CustomEffectRemovedCause)v.Cause);
        }, static plugin => plugin.HasCustomEffectRemovedSubscribers,
            static (plugin, payload) => plugin.DispatchCustomEffectRemovedTyped(payload), "custom_effect_removed", eager: false);

    internal void ItemUseCompleted(ItemUseCompletedV1 value, string? id, string? snapshot) =>
        Deliver((value, id, snapshot), static v => new ItemUseCompletedEvent(v.value.ConnectionId,
                v.value.NetId, v.value.PlayerId, v.value.Incarnation, v.value.Serial,
                (SLForge.SDK.Features.Items.ItemTypeId)v.value.ItemType, v.id, v.snapshot,
                v.value.InstanceGeneration, v.value.TypeGeneration),
            static plugin => plugin.HasItemUseCompletedSubscribers,
            static (plugin, payload) => plugin.DispatchItemUseCompletedTyped(payload), "item_use_completed", eager: false);

    internal void PlayerHandcuffed(HandcuffedPostV1 value) =>
        Deliver(value, static v => new PlayerHandcuffedEvent(v.Victim.ConnectionId, v.Victim.NetId,
                v.Victim.PlayerId, v.Victim.Incarnation, v.Attacker.ConnectionId >= 0 ? v.Attacker.ConnectionId : null, v.Attacker.NetId, v.Attacker.PlayerId, v.Attacker.Incarnation),
            static plugin => plugin.HasPlayerHandcuffedSubscribers,
            static (plugin, payload) => plugin.DispatchPlayerHandcuffedTyped(payload), "player_handcuffed", eager: false);

    internal void PlayerHandcuffsRemoved(HandcuffsRemovedPostV1 value) =>
        Deliver(value, static v => new PlayerHandcuffsRemovedEvent(v.Victim.ConnectionId, v.Victim.NetId,
                v.Victim.PlayerId, v.Victim.Incarnation, (HandcuffsRemovedCause)v.Cause),
            static plugin => plugin.HasPlayerHandcuffsRemovedSubscribers,
            static (plugin, payload) => plugin.DispatchPlayerHandcuffsRemovedTyped(payload), "player_handcuffs_removed", eager: false);

    internal void IntercomUsageStarted(PlayerIdentityV1 value) =>
        Deliver(value, static v => new IntercomUsageStartedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation),
            static plugin => plugin.HasIntercomUsageStartedSubscribers,
            static (plugin, payload) => plugin.DispatchIntercomUsageStartedTyped(payload), "intercom_usage_started", eager: false);

    internal void IntercomUsageEnded() =>
        Deliver(0, static _ => new IntercomUsageEndedEvent(),
            static plugin => plugin.HasIntercomUsageEndedSubscribers,
            static (plugin, payload) => plugin.DispatchIntercomUsageEndedTyped(payload), "intercom_usage_ended", eager: false);

    internal void WarheadStarted(bool automatic) =>
        Deliver(automatic, static v => new WarheadStartedEvent(v),
            static plugin => plugin.HasWarheadStartedSubscribers,
            static (plugin, payload) => plugin.DispatchWarheadStartedTyped(payload), "warhead_started", eager: false);

    internal void WarheadDetonated() =>
        Deliver(0, static _ => new WarheadDetonatedEvent(),
            static plugin => plugin.HasWarheadDetonatedSubscribers,
            static (plugin, payload) => plugin.DispatchWarheadDetonatedTyped(payload), "warhead_detonated", eager: false);

    internal void WarheadCancelled(PlayerIdentityV1 value) =>
        Deliver(value, static v => new WarheadCancelledEvent(v.ConnectionId < 0 ? null : new PlayerIncarnationIdentity(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation)),
            static plugin => plugin.HasWarheadCancelledSubscribers,
            static (plugin, payload) => plugin.DispatchWarheadCancelledTyped(payload), "warhead_cancelled", eager: false);

    internal void WarheadLeverToggled(WarheadLeverPostV1 value) =>
        Deliver(value, static v => new WarheadLeverToggledEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId, v.Actor.Incarnation, v.Panel, v.Enabled != 0),
            static plugin => plugin.HasWarheadLeverToggledSubscribers,
            static (plugin, payload) => plugin.DispatchWarheadLeverToggledTyped(payload), "warhead_lever_toggled", eager: false);

    internal void WarheadPanelUnlocked(WarheadUnlockPostV1 value) =>
        Deliver(value, static v => new WarheadPanelUnlockedEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId, v.Actor.Incarnation, v.Panel),
            static plugin => plugin.HasWarheadPanelUnlockedSubscribers,
            static (plugin, payload) => plugin.DispatchWarheadPanelUnlockedTyped(payload), "warhead_panel_unlocked", eager: false);

    internal void ItemSelected(ItemSelectedPostV1 value) =>
        Deliver(value, static v => new ItemSelectedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.PreviousSerial, (SLForge.SDK.Features.Items.ItemTypeId)v.PreviousType, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType),
            static plugin => plugin.HasItemSelectedSubscribers,
            static (plugin, payload) => plugin.DispatchItemSelectedTyped(payload), "item_selected", eager: false);

    internal void ItemRemoved(ItemRemovedPostV1 value) =>
        Deliver(value, static v => new ItemRemovedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType, (ItemRemovalCause)v.Cause),
            static plugin => plugin.HasItemRemovedSubscribers,
            static (plugin, payload) => plugin.DispatchItemRemovedTyped(payload), "item_removed", eager: false);

    internal void AttachmentChanged(AttachmentChangedPostV1 value) =>
        Deliver(value, static v => new AttachmentChangedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType, v.OldCode, v.NewCode),
            static plugin => plugin.HasAttachmentChangedSubscribers,
            static (plugin, payload) => plugin.DispatchAttachmentChangedTyped(payload), "attachment_changed", eager: false);

    internal void ItemUseStarted(ItemUsePostV1 value) =>
        Deliver(value, static v => new ItemUseStartedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType),
            static plugin => plugin.HasItemUseStartedSubscribers,
            static (plugin, payload) => plugin.DispatchItemUseStartedTyped(payload), "item_use_started", eager: false);

    internal void ItemUseActivated(ItemUsePostV1 value) =>
        Deliver(value, static v => new ItemUseActivatedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType),
            static plugin => plugin.HasItemUseActivatedSubscribers,
            static (plugin, payload) => plugin.DispatchItemUseActivatedTyped(payload), "item_use_activated", eager: false);

    internal void ItemUseCancelled(ItemUsePostV1 value) =>
        Deliver(value, static v => new ItemUseCancelledEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType),
            static plugin => plugin.HasItemUseCancelledSubscribers,
            static (plugin, payload) => plugin.DispatchItemUseCancelledTyped(payload), "item_use_cancelled", eager: false);

    internal void ReloadStarted(ReloadPostV1 value) =>
        Deliver(value, static v => new ReloadStartedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType, v.Unloading != 0),
            static plugin => plugin.HasReloadStartedSubscribers,
            static (plugin, payload) => plugin.DispatchReloadStartedTyped(payload), "reload_started", eager: false);

    internal void ReloadCompleted(ReloadPostV1 value) =>
        Deliver(value, static v => new ReloadCompletedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType, v.Unloading != 0),
            static plugin => plugin.HasReloadCompletedSubscribers,
            static (plugin, payload) => plugin.DispatchReloadCompletedTyped(payload), "reload_completed", eager: false);

    internal void ReloadCancelled(ReloadPostV1 value) =>
        Deliver(value, static v => new ReloadCancelledEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType, v.Unloading != 0),
            static plugin => plugin.HasReloadCancelledSubscribers,
            static (plugin, payload) => plugin.DispatchReloadCancelledTyped(payload), "reload_cancelled", eager: false);

    internal void Scp914Activated(SLForge.Greenfield.Wire.Scp914Activated value) =>
        Deliver(value, static v => new Scp914ActivatedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation, (Scp914Setting)v.Setting),
            static plugin => plugin.HasScp914ActivatedSubscribers,
            static (plugin, payload) => plugin.DispatchScp914ActivatedTyped(payload), "scp914_activated", eager: false);

    internal void Scp914KnobChanged(SLForge.Greenfield.Wire.Scp914KnobChanged value) =>
        Deliver(value, static v => new Scp914KnobChangedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation, (Scp914Setting)v.Previous, (Scp914Setting)v.Current),
            static plugin => plugin.HasScp914KnobChangedSubscribers,
            static (plugin, payload) => plugin.DispatchScp914KnobChangedTyped(payload), "scp914_knob_changed", eager: false);

    internal void Scp914CycleCompleted(SLForge.Greenfield.Wire.Scp914CycleCompleted value) =>
        Deliver(value, static v => new Scp914CycleCompletedEvent(v.ConnectionId == -1 ? null : new PlayerIncarnationIdentity(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation), (Scp914Setting)v.Setting, v.Mode),
            static plugin => plugin.HasScp914CycleCompletedSubscribers,
            static (plugin, payload) => plugin.DispatchScp914CycleCompletedTyped(payload), "scp914_cycle_completed", eager: false);

    internal void PlayerAdded(PlayerEvent value) =>
        Deliver(value, static v => v,
            static plugin => plugin.HasPlayerSubscribers(1),
            static (plugin, player) => plugin.DispatchPlayerTyped(1, player),
            "player_added", eager: false);

    internal void PlayerJoined(PlayerEvent value) =>
        Deliver(value, static v => v,
            static plugin => plugin.HasPlayerSubscribers(2),
            static (plugin, player) => plugin.DispatchPlayerTyped(2, player),
            "player_joined", eager: false);

    internal void PlayerEscaped(PlayerEscapedPostV1 value) =>
        Deliver(value, static v => new PlayerEscapedEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId,
                v.Actor.Incarnation, (EscapeScenario)v.Scenario, (RoleTypeId)v.NewRole),
            static plugin => plugin.HasPlayerEscapedSubscribers,
            static (plugin, payload) => plugin.DispatchPlayerEscapedTyped(payload),
            "player_escaped", eager: false);

    internal void PlayerTeleported(PlayerTeleportedPostV1 value) =>
        Deliver(value, static v => new PlayerTeleportedEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId,
                v.Actor.Incarnation, new System.Numerics.Vector3(v.FromX, v.FromY, v.FromZ),
                new System.Numerics.Vector3(v.ToX, v.ToY, v.ToZ)),
            static plugin => plugin.HasPlayerTeleportedSubscribers,
            static (plugin, payload) => plugin.DispatchPlayerTeleportedTyped(payload),
            "player_teleported", eager: false);

    internal void AbilityUsed(SessionAbilityUsedV1 value) =>
        Deliver(value, static v => new AbilityUsedEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId,
                v.Actor.Incarnation, (RoleTypeId)v.Role, v.AbilityIndex),
            static plugin => plugin.HasAbilityUsedSubscribers,
            static (plugin, payload) => plugin.DispatchAbilityUsedTyped(payload),
            "ability_used", eager: false);

    internal void TeslaShocked(SessionTeslaShockedV1 value) =>
        Deliver(value, static v => new TeslaShockedEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId,
                v.Actor.Incarnation, v.GateNetId),
            static plugin => plugin.HasTeslaShockedSubscribers,
            static (plugin, payload) => plugin.DispatchTeslaShockedTyped(payload),
            "tesla_shocked", eager: false);

    internal void DecontaminationPhaseChanged(SessionDecontaminationPhaseV1 value) =>
        Deliver(value, static v => new DecontaminationPhaseChangedEvent(v.PhaseIndex, v.Elapsed),
            static plugin => plugin.HasDecontaminationPhaseChangedSubscribers,
            static (plugin, payload) => plugin.DispatchDecontaminationPhaseChangedTyped(payload),
            "decontamination_phase_changed", eager: false);

    internal void PlayerLeaving(PlayerIdentityV1 value) =>
        Deliver(value, static v => new PlayerEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation),
            static plugin => plugin.HasPlayerSubscribers(3),
            static (plugin, player) => plugin.DispatchPlayerTyped(3, player),
            "player_leaving", eager: false);

    internal void VoiceChannelChanged(VoiceChannelChangedPostV1 value) =>
        Deliver(value, static v => new VoiceChannelChangedEvent(v.Actor.ConnectionId, v.Actor.NetId,
                v.Actor.PlayerId, v.Actor.Incarnation, (VoiceChannel)v.Channel),
            static plugin => plugin.HasVoiceChannelChangedSubscribers,
            static (plugin, payload) => plugin.DispatchVoiceChannelChangedTyped(payload),
            "voice_channel_changed", eager: false);

    internal void MuteFlagsChanged(MuteFlagsChangedPostV1 value) =>
        Deliver(value, static v => new MuteFlagsChangedEvent(v.Actor.ConnectionId, v.Actor.NetId,
                v.Actor.PlayerId, v.Actor.Incarnation, (SLForge.SDK.Features.Players.VoiceMuteFlags)v.Flags),
            static plugin => plugin.HasMuteFlagsChangedSubscribers,
            static (plugin, payload) => plugin.DispatchMuteFlagsChangedTyped(payload),
            "mute_flags_changed", eager: false);

    internal void VoiceStartedTransmitting(PlayerIdentityV1 value) =>
        Deliver(value, static v => new VoiceStartedTransmittingEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation),
            static plugin => plugin.HasVoiceStartedTransmittingSubscribers,
            static (plugin, payload) => plugin.DispatchVoiceStartedTransmittingTyped(payload),
            "voice_started_transmitting", eager: false);

    internal void ShotFired(ShotFiredPostV1 value) =>
        Deliver(value, static v => new ShotFiredEvent(v.Actor.ConnectionId, v.Actor.NetId,
                v.Actor.PlayerId, v.Actor.Incarnation, v.Serial, (ItemTypeId)v.ItemType,
                (ItemTypeId)v.AmmoType, v.Bullets),
            static plugin => plugin.HasShotFiredSubscribers,
            static (plugin, payload) => plugin.DispatchShotFiredTyped(payload),
            "shot_fired", eager: false);

    internal void DryFired(DryFiredPostV1 value) =>
        Deliver(value, static v => new DryFiredEvent(v.Actor.ConnectionId, v.Actor.NetId,
                v.Actor.PlayerId, v.Actor.Incarnation, v.Serial, (ItemTypeId)v.ItemType),
            static plugin => plugin.HasDryFiredSubscribers,
            static (plugin, payload) => plugin.DispatchDryFiredTyped(payload),
            "dry_fired", eager: false);


    internal void ThrowableThrown(ThrowableThrownPostV1 value) =>
        Deliver(value, static v => new ThrowableThrownEvent(v.Actor.ConnectionId, v.Actor.NetId,
                v.Actor.PlayerId, v.Actor.Incarnation, v.Serial, (ItemTypeId)v.ItemType,
                v.ProjectileNetId, v.Full == 1, v.Cooked == 1),
            static plugin => plugin.HasThrowableThrownSubscribers,
            static (plugin, payload) => plugin.DispatchThrowableThrownTyped(payload),
            "throwable_thrown", eager: false);

    internal void GrenadeExploded(GrenadeExplodedPostV1 value) =>
        Deliver(value, static v => new GrenadeExplodedEvent(
                v.Attacker.ConnectionId < 0 ? null : new PlayerIncarnationIdentity(v.Attacker.ConnectionId,
                    v.Attacker.NetId, v.Attacker.PlayerId, v.Attacker.Incarnation),
                new System.Numerics.Vector3(v.PositionX, v.PositionY, v.PositionZ)),
            static plugin => plugin.HasGrenadeExplodedSubscribers,
            static (plugin, payload) => plugin.DispatchGrenadeExplodedTyped(payload),
            "grenade_exploded", eager: false);

    internal void LandlineUsed(LocalObservationPayloads.Landline value) =>
        Deliver(value, static v => v.ToEvent(),
            static plugin => plugin.HasLandlineUsedSubscribers,
            static (plugin, payload) => plugin.DispatchLandlineUsedTyped(payload),
            "landline_used", eager: false);

    internal void SpectatingTargetChanged(LocalObservationPayloads.Spectating value) =>
        Deliver(value, static v => v.ToEvent(),
            static plugin => plugin.HasSpectatingTargetChangedSubscribers,
            static (plugin, payload) => plugin.DispatchSpectatingTargetChangedTyped(payload),
            "spectating_target_changed", eager: false);

    internal void WaveSpawned(WaveSpawnedPostV1 value) =>
        Deliver(value, static v => new WaveSpawnedEvent((WaveKind)v.Wave, v.Spawned),
            static plugin => plugin.HasWaveSpawnedSubscribers,
            static (plugin, payload) => plugin.DispatchWaveSpawnedTyped(payload),
            "wave_spawned", eager: false);

    internal void RoundRestartRequested(RoundRestartRequestedPostV1 value) =>
        Deliver(value, static v => new RoundRestartRequestedEvent(v.Automatic == 1),
            static plugin => plugin.HasRoundRestartRequestedSubscribers,
            static (plugin, payload) => plugin.DispatchRoundRestartRequestedTyped(payload),
            "round_restart_requested", eager: false);

    internal void WaitingForPlayersEntered(WaitingForPlayersEnteredV1 value) =>
        Deliver(value, static v => new WaitingForPlayersEnteredEvent(v.SceneId),
            static plugin => plugin.HasWaitingForPlayersEnteredSubscribers,
            static (plugin, payload) => plugin.DispatchWaitingForPlayersEnteredTyped(payload),
            "waiting_for_players_entered", eager: false);

    internal void RoundStarted(int playersSpawned) =>
        Deliver(playersSpawned, static s => new RoundStartedEvent(s),
            static plugin => plugin.HasRoundStartedSubscribers,
            static (plugin, value) => plugin.DispatchRoundStartedTyped(value),
            "round_started", eager: false);

    internal void RoundEnded(RoundWinner winner) =>
        Deliver(winner, static s => new RoundEndedEvent(s),
            static plugin => plugin.HasRoundEndedSubscribers,
            static (plugin, value) => plugin.DispatchRoundEndedTyped(value),
            "round_ended", eager: false);

    internal void RoundRestarted() =>
        Deliver(0, static _ => new RoundRestartedEvent(),
            static plugin => plugin.HasRoundRestartedSubscribers,
            static (plugin, value) => plugin.DispatchRoundRestartedTyped(value),
            "round_restarted", eager: false);

    internal bool ConnectionOpening(int connection, bool cancelled)
    {
        const string operation = "connection_opening";
        using var active = plugins.EnterCallbacks();
        for (int i = 0, count = active.Count; i < count; i++)
        {
            ActivePlugin<Plugin> item = active[i];
            var plugin = item.Instance;
            if (!plugin.HasConnectionOpeningSubscribers) continue;
            var args = new ConnectionOpeningEvent(connection, cancelled);
            long started = Stopwatch.GetTimestamp();
            object? previous = SlForgeNative.SubscriptionTag;
            try
            {
                SlForgeNative.SubscriptionTag = item.Owner;
                plugin.DispatchConnectionOpeningTyped(args);
                cancelled |= args.IsCancelled;
            }
            catch (Exception error)
            {
                try { recordFailure(item.Owner.Id, operation, error); }
                catch (Exception) { }
            }
            finally
            {
                SlForgeNative.SubscriptionTag = previous;
                try { recordCost(item.Owner.Id, operation, started); }
                catch (Exception) { }
            }
        }
        return cancelled;
    }

    internal CustomEffectProposal BeforeCustomEffectApplied(PlayerIdentityV1 owner, string typeId, CustomEffectProposal staged)
    {
        const string operation = "before_custom_effect_applied";
        using var active = plugins.EnterCallbacks();
        for (int i = 0, count = active.Count; i < count; i++)
        {
            ActivePlugin<Plugin> item = active[i];
            var plugin = item.Instance;
            if (!plugin.HasBeforeCustomEffectAppliedSubscribers) continue;
            var args = new BeforeCustomEffectAppliedEvent(owner.ConnectionId, owner.NetId, owner.PlayerId,
                owner.Incarnation, typeId, staged.Intensity, staged.Duration, staged.HealPerSec, staged.Cancelled != 0);
            long started = Stopwatch.GetTimestamp();
            object? previous = SlForgeNative.SubscriptionTag;
            try
            {
                SlForgeNative.SubscriptionTag = item.Owner;
                plugin.DispatchBeforeCustomEffectAppliedTyped(args);
                if (args.IsCancelled) staged.Cancelled = 1;
                bool unchanged = args.Intensity.Equals(staged.Intensity)
                    && args.DurationSeconds.Equals(staged.Duration) && args.HealPerSecond.Equals(staged.HealPerSec);
                if (!unchanged && (!float.IsFinite(args.Intensity) || args.Intensity is < 0 or > BeforeCustomEffectAppliedEvent.MaxIntensity
                    || !float.IsFinite(args.DurationSeconds) || args.DurationSeconds is <= 0 or > BeforeCustomEffectAppliedEvent.MaxDurationSeconds
                    || !float.IsFinite(args.HealPerSecond) || args.HealPerSecond is < 0 or > BeforeCustomEffectAppliedEvent.MaxHealPerSecond))
                    throw new ArgumentOutOfRangeException(nameof(args), "Invalid custom effect parameters");
                staged.Intensity = args.Intensity;
                staged.Duration = args.DurationSeconds;
                staged.HealPerSec = args.HealPerSecond;
            }
            catch (Exception error)
            {
                try { recordFailure(item.Owner.Id, operation, error); }
                catch (Exception) { }
            }
            finally
            {
                SlForgeNative.SubscriptionTag = previous;
                try { recordCost(item.Owner.Id, operation, started); }
                catch (Exception) { }
            }
        }
        return staged;
    }

    internal void RoleChanged(RoleChangedEvent value) =>
        Deliver(value, static v => v, static p => p.HasRoleChangedSubscribers,
            static (p, v) => p.DispatchRoleChangedTyped(v),
            "role_changed", eager: false);

    internal void PlayerDied(PlayerDiedEvent value) =>
        Deliver(value, static v => v, static p => p.HasDiedSubscribers,
            static (p, v) => p.DispatchDiedTyped(v),
            "player_died", eager: false);

    private void Deliver<TState, TEvent>(TState state, Func<TState, TEvent> makePayload,
        Predicate<Plugin> interested, Action<Plugin, TEvent> publish, string operation, bool eager)
    {
        using var active = plugins.EnterCallbacks();
        bool materialized = eager;
        TEvent payload = eager ? makePayload(state) : default!;
        for (int i = 0, count = active.Count; i < count; i++)
        {
            ActivePlugin<Plugin> item = active[i];
            if (!interested(item.Instance)) continue;
            long started = Stopwatch.GetTimestamp();
            object? previous = SlForgeNative.SubscriptionTag;
            try
            {
                SlForgeNative.SubscriptionTag = item.Owner;
                if (!materialized)
                {
                    payload = makePayload(state);
                    materialized = true;
                }
                publish(item.Instance, payload);
            }
            catch (Exception error)
            {
                try { recordFailure(item.Owner.Id, operation, error); }
                catch (Exception) { /* An optional diagnostic sink cannot stop neighboring plugins. */ }
            }
            finally
            {
                SlForgeNative.SubscriptionTag = previous;
                try { recordCost(item.Owner.Id, operation, started); }
                catch (Exception) { /* Timing is best effort. */ }
            }
        }
    }
}
