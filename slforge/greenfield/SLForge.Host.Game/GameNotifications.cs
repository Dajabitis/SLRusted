using System.Diagnostics;
using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;
using SLForge.SDK.Native;
using SLForge.Greenfield.Wire;

namespace SLForge.Host.Game;

public sealed class GameNotifications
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
            static plugin => plugin.LegacyPlayerHealed is not null || plugin.HasHealedSubscribers,
            static (plugin, value) =>
            {
                plugin.DispatchHealedTyped(value);
                plugin.LegacyPlayerHealed?.Invoke(value);
            },
            "player_healed", eager: true);
    }

    public void FirearmAdsChanged(PlayerIncarnationIdentity player, ushort serial, int itemType, bool aimed)
    {
        if (player.ConnectionId < 0 || !player.IsComplete) throw new ArgumentException("Firearm ADS requires a live player identity.", nameof(player));
        Deliver((player, serial, itemType, aimed),
            static state => new FirearmAdsChangedEvent(state.player, state.serial, state.itemType, state.aimed),
            static plugin => plugin.HasSubscribers(PluginNotifications.FirearmAdsChanged),
            static (plugin, value) => plugin.PublishNotification(PluginNotifications.FirearmAdsChanged, value),
            "firearm_ads_changed", eager: false);
    }

    internal void ItemPickedUp(PlayerIncarnationIdentity player, uint serial, ItemTypeId itemType, uint pickupNetId,
        bool fromLocker, ItemPickupSource source)
    {
        Deliver((player, serial, itemType, pickupNetId, fromLocker, source),
            static s => new ItemPickedUpEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation,
                s.serial, s.itemType, s.pickupNetId, s.fromLocker, s.source),
            static plugin => plugin.LegacyItemPickedUp is not null || plugin.HasItemPickedUpSubscribers,
            static (plugin, value) => plugin.DispatchItemPickedUpCompat(value, plugin.LegacyItemPickedUp is not null),
            "item_picked_up", eager: true);
    }

    internal void ItemDropped(PlayerIncarnationIdentity player, uint serial, ItemTypeId itemType,
        uint pickupNetId, ItemDropReason reason)
    {
        Deliver((player, serial, itemType, pickupNetId, reason),
            static s => new ItemDroppedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation,
                s.serial, s.itemType, s.pickupNetId, s.reason),
            static plugin => plugin.LegacyItemDropped is not null || plugin.HasItemDroppedSubscribers,
            static (plugin, value) => plugin.DispatchItemDroppedCompat(value, plugin.LegacyItemDropped is not null),
            "item_dropped", eager: false);
    }

    internal void GeneratorStarted(PlayerIncarnationIdentity player, uint generatorNetId)
    {
        Deliver((player, generatorNetId),
            static s => new GeneratorStartedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.generatorNetId, 1),
            static plugin => plugin.LegacyGeneratorStarted is not null || plugin.HasGeneratorStartedSubscribers,
            static (plugin, value) =>
            {
                plugin.DispatchGeneratorStartedTyped(value);
                plugin.LegacyGeneratorStarted?.Invoke(value);
            },
            "generator_started", eager: false);
    }

    internal void GeneratorEngaged(PlayerIncarnationIdentity? player, uint generatorNetId)
    {
        Deliver((player, generatorNetId),
            static s => new GeneratorEngagedEvent(s.generatorNetId, s.player),
            static plugin => plugin.LegacyGeneratorEngaged is not null || plugin.HasGeneratorEngagedSubscribers,
            static (plugin, value) =>
            {
                plugin.DispatchGeneratorEngagedTyped(value);
                plugin.LegacyGeneratorEngaged?.Invoke(value);
            },
            "generator_engaged", eager: false);
    }

    internal void GeneratorUnlocked(PlayerIncarnationIdentity player, uint generatorNetId)
    {
        Deliver((player, generatorNetId),
            static s => new GeneratorUnlockedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.generatorNetId),
            static plugin => plugin.LegacyGeneratorUnlocked is not null || plugin.HasGeneratorUnlockedSubscribers,
            static (plugin, value) =>
            {
                plugin.DispatchGeneratorUnlockedTyped(value);
                plugin.LegacyGeneratorUnlocked?.Invoke(value);
            },
            "generator_unlocked", eager: false);
    }

    internal void GeneratorDoorToggled(PlayerIncarnationIdentity player, uint generatorNetId, bool flag)
    {
        Deliver((player, generatorNetId, flag),
            static s => new GeneratorDoorToggledEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.generatorNetId, s.flag),
            static plugin => plugin.LegacyGeneratorDoorToggled is not null || plugin.HasGeneratorDoorToggledSubscribers,
            static (plugin, value) =>
            {
                plugin.DispatchGeneratorDoorToggledTyped(value);
                plugin.LegacyGeneratorDoorToggled?.Invoke(value);
            },
            "generator_door_toggled", eager: false);
    }

    internal void GeneratorActivationStopped(PlayerIncarnationIdentity player, uint generatorNetId, bool flag)
    {
        Deliver((player, generatorNetId, flag),
            static s => new GeneratorActivationStoppedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.generatorNetId, s.flag),
            static plugin => plugin.LegacyGeneratorActivationStopped is not null || plugin.HasGeneratorActivationStoppedSubscribers,
            static (plugin, value) =>
            {
                plugin.DispatchGeneratorActivationStoppedTyped(value);
                plugin.LegacyGeneratorActivationStopped?.Invoke(value);
            },
            "generator_activation_stopped", eager: false);
    }

    internal void DoorInteracted(PlayerIncarnationIdentity player, uint door_net_id, int collider_id, bool opened) =>
        Deliver((player, door_net_id, collider_id, opened),
            static s => new DoorInteractedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.door_net_id, s.collider_id, s.opened),
            static plugin => plugin.LegacyDoorInteracted is not null || plugin.HasDoorInteractedSubscribers,
            static (plugin, value) =>
            {
                plugin.DispatchDoorInteractedTyped(value);
                plugin.LegacyDoorInteracted?.Invoke(value);
            },
            "door_interacted", eager: false);

    internal void ElevatorUsed(PlayerIncarnationIdentity player, uint elevator_net_id, int collider_id) =>
        Deliver((player, elevator_net_id, collider_id),
            static s => new ElevatorUsedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.elevator_net_id, s.collider_id),
            static plugin => plugin.LegacyElevatorUsed is not null || plugin.HasElevatorUsedSubscribers,
            static (plugin, value) =>
            {
                plugin.DispatchElevatorUsedTyped(value);
                plugin.LegacyElevatorUsed?.Invoke(value);
            },
            "elevator_used", eager: false);

    internal void LockerToggled(PlayerIncarnationIdentity player, uint locker_net_id, uint chamber, int collider_id, bool opened) =>
        Deliver((player, locker_net_id, chamber, collider_id, opened),
            static s => new LockerToggledEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.locker_net_id, s.chamber, s.collider_id, s.opened),
            static plugin => plugin.LegacyLockerToggled is not null || plugin.HasLockerToggledSubscribers,
            static (plugin, value) =>
            {
                plugin.DispatchLockerToggledTyped(value);
                plugin.LegacyLockerToggled?.Invoke(value);
            },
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
            var legacy = plugin.LegacyBeforeDamage;
            if (legacy is null && !plugin.HasDamageSubscribers) continue;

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
                if (legacy is not null)
                {
                    var beforeVirtual = (args.Damage, args.IsCancelled);
                    try { legacy(args); }
                    catch (Exception error)
                    {
                        args.RestoreState(beforeVirtual.Damage, beforeVirtual.IsCancelled);
                        try { recordFailure(item.Owner.Id, operation, error); }
                        catch (Exception) { /* Diagnostics cannot stop evaluation. */ }
                    }
                }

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
            static plugin => plugin.LegacyPocketDimensionCaptured is not null || plugin.HasPocketDimensionCapturedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchPocketDimensionCapturedTyped(payload);
                plugin.LegacyPocketDimensionCaptured?.Invoke(payload);
            }, "pocket_dimension_captured", eager: false);

    internal void PocketDimensionEscaped(PlayerIdentityV1 value) =>
        Deliver(value, static v => new PocketDimensionEscapedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation),
            static plugin => plugin.LegacyPocketDimensionEscaped is not null || plugin.HasPocketDimensionEscapedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchPocketDimensionEscapedTyped(payload);
                plugin.LegacyPocketDimensionEscaped?.Invoke(payload);
            }, "pocket_dimension_escaped", eager: false);

    internal void PocketDimensionFailed(PlayerIdentityV1 value) =>
        Deliver(value, static v => new PocketDimensionFailedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation),
            static plugin => plugin.LegacyPocketDimensionFailed is not null || plugin.HasPocketDimensionFailedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchPocketDimensionFailedTyped(payload);
                plugin.LegacyPocketDimensionFailed?.Invoke(payload);
            }, "pocket_dimension_failed", eager: false);

    internal void ConnectionOpened(ConnectionStateV1 value) =>
        Deliver(value, static row => new ConnectionEvent(row.ConnectionId),
            static plugin => plugin.LegacyConnectionOpened is not null || plugin.HasConnectionOpenedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchConnectionOpenedTyped(payload);
                plugin.LegacyConnectionOpened?.Invoke(payload);
            }, "connection_opened", eager: false);

    internal void ConnectionClosed(ConnectionStateV1 value) =>
        Deliver(value, static row => new ConnectionEvent(row.ConnectionId),
            static plugin => plugin.LegacyConnectionClosed is not null || plugin.HasConnectionClosedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchConnectionClosedTyped(payload);
                plugin.LegacyConnectionClosed?.Invoke(payload);
            }, "connection_closed", eager: false);

    internal void EffectStateChanged(StockEffectStateV1 value, string name) =>
        Deliver((value, name), static row =>
        {
            var v = row.value;
            return new EffectStateChangedEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId, v.Actor.Incarnation,
                row.name, (byte)v.Intensity, v.Enabled != 0);
        }, static plugin => plugin.LegacyEffectStateChanged is not null || plugin.HasEffectSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchEffectTyped(payload);
                plugin.LegacyEffectStateChanged?.Invoke(payload);
            }, "effect_changed", eager: false);

    internal void CustomEffectApplied(CustomEffectPostV1 value, string type) =>
        Deliver((value, type), static row =>
        {
            var v = row.value;
            return new CustomEffectAppliedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation,
                row.type, v.InstanceGeneration, v.Intensity, v.Remaining);
        }, static plugin => plugin.LegacyCustomEffectApplied is not null || plugin.HasCustomEffectAppliedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchCustomEffectAppliedTyped(payload);
                plugin.LegacyCustomEffectApplied?.Invoke(payload);
            }, "custom_effect_applied", eager: false);

    internal void CustomEffectRemoved(CustomEffectPostV1 value, string type) =>
        Deliver((value, type), static row =>
        {
            var v = row.value;
            return new CustomEffectRemovedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation,
                row.type, v.InstanceGeneration, (CustomEffectRemovedCause)v.Cause);
        }, static plugin => plugin.LegacyCustomEffectRemoved is not null || plugin.HasCustomEffectRemovedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchCustomEffectRemovedTyped(payload);
                plugin.LegacyCustomEffectRemoved?.Invoke(payload);
            }, "custom_effect_removed", eager: false);

    internal void ItemUseCompleted(ItemUseCompletedV1 value, string? id, string? snapshot) =>
        Deliver((value, id, snapshot), static v => new ItemUseCompletedEvent(v.value.ConnectionId,
                v.value.NetId, v.value.PlayerId, v.value.Incarnation, v.value.Serial,
                (SLForge.SDK.Features.Items.ItemTypeId)v.value.ItemType, v.id, v.snapshot,
                v.value.InstanceGeneration, v.value.TypeGeneration),
            static plugin => plugin.LegacyItemUseCompleted is not null || plugin.HasItemUseCompletedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchItemUseCompletedTyped(payload);
                plugin.LegacyItemUseCompleted?.Invoke(payload);
            }, "item_use_completed", eager: false);

    internal void PlayerHandcuffed(HandcuffedPostV1 value) =>
        Deliver(value, static v => new PlayerHandcuffedEvent(v.Victim.ConnectionId, v.Victim.NetId,
                v.Victim.PlayerId, v.Victim.Incarnation, v.Attacker.ConnectionId >= 0 ? v.Attacker.ConnectionId : null, v.Attacker.NetId, v.Attacker.PlayerId, v.Attacker.Incarnation),
            static plugin => plugin.LegacyPlayerHandcuffed is not null || plugin.HasPlayerHandcuffedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchPlayerHandcuffedTyped(payload);
                plugin.LegacyPlayerHandcuffed?.Invoke(payload);
            }, "player_handcuffed", eager: false);

    internal void PlayerHandcuffsRemoved(HandcuffsRemovedPostV1 value) =>
        Deliver(value, static v => new PlayerHandcuffsRemovedEvent(v.Victim.ConnectionId, v.Victim.NetId,
                v.Victim.PlayerId, v.Victim.Incarnation, (HandcuffsRemovedCause)v.Cause),
            static plugin => plugin.LegacyPlayerHandcuffsRemoved is not null || plugin.HasPlayerHandcuffsRemovedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchPlayerHandcuffsRemovedTyped(payload);
                plugin.LegacyPlayerHandcuffsRemoved?.Invoke(payload);
            }, "player_handcuffs_removed", eager: false);

    internal void IntercomUsageStarted(PlayerIdentityV1 value) =>
        Deliver(value, static v => new IntercomUsageStartedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation),
            static plugin => plugin.LegacyIntercomUsageStarted is not null || plugin.HasIntercomUsageStartedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchIntercomUsageStartedTyped(payload);
                plugin.LegacyIntercomUsageStarted?.Invoke(payload);
            }, "intercom_usage_started", eager: false);

    internal void IntercomUsageEnded() =>
        Deliver(0, static _ => new IntercomUsageEndedEvent(),
            static plugin => plugin.LegacyIntercomUsageEnded is not null || plugin.HasIntercomUsageEndedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchIntercomUsageEndedTyped(payload);
                plugin.LegacyIntercomUsageEnded?.Invoke(payload);
            }, "intercom_usage_ended", eager: false);

    internal void WarheadStarted(bool automatic) =>
        Deliver(automatic, static v => new WarheadStartedEvent(v),
            static plugin => plugin.LegacyWarheadStarted is not null || plugin.HasWarheadStartedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchWarheadStartedTyped(payload);
                plugin.LegacyWarheadStarted?.Invoke(payload);
            }, "warhead_started", eager: false);

    internal void WarheadDetonated() =>
        Deliver(0, static _ => new WarheadDetonatedEvent(),
            static plugin => plugin.LegacyWarheadDetonated is not null || plugin.HasWarheadDetonatedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchWarheadDetonatedTyped(payload);
                plugin.LegacyWarheadDetonated?.Invoke(payload);
            }, "warhead_detonated", eager: false);

    internal void WarheadCancelled(PlayerIdentityV1 value) =>
        Deliver(value, static v => new WarheadCancelledEvent(v.ConnectionId < 0 ? null : new PlayerIncarnationIdentity(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation)),
            static plugin => plugin.LegacyWarheadCancelled is not null || plugin.HasWarheadCancelledSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchWarheadCancelledTyped(payload);
                plugin.LegacyWarheadCancelled?.Invoke(payload);
            }, "warhead_cancelled", eager: false);

    internal void WarheadLeverToggled(WarheadLeverPostV1 value) =>
        Deliver(value, static v => new WarheadLeverToggledEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId, v.Actor.Incarnation, v.Panel, v.Enabled != 0),
            static plugin => plugin.LegacyWarheadLeverToggled is not null || plugin.HasWarheadLeverToggledSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchWarheadLeverToggledTyped(payload);
                plugin.LegacyWarheadLeverToggled?.Invoke(payload);
            }, "warhead_lever_toggled", eager: false);

    internal void WarheadPanelUnlocked(WarheadUnlockPostV1 value) =>
        Deliver(value, static v => new WarheadPanelUnlockedEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId, v.Actor.Incarnation, v.Panel),
            static plugin => plugin.LegacyWarheadPanelUnlocked is not null || plugin.HasWarheadPanelUnlockedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchWarheadPanelUnlockedTyped(payload);
                plugin.LegacyWarheadPanelUnlocked?.Invoke(payload);
            }, "warhead_panel_unlocked", eager: false);

    internal void ItemSelected(ItemSelectedPostV1 value) =>
        Deliver(value, static v => new ItemSelectedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.PreviousSerial, (SLForge.SDK.Features.Items.ItemTypeId)v.PreviousType, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType),
            static plugin => plugin.LegacyItemSelected is not null || plugin.HasItemSelectedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchItemSelectedTyped(payload);
                plugin.LegacyItemSelected?.Invoke(payload);
            }, "item_selected", eager: false);

    internal void ItemRemoved(ItemRemovedPostV1 value) =>
        Deliver(value, static v => new ItemRemovedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType, (ItemRemovalCause)v.Cause),
            static plugin => plugin.LegacyItemRemoved is not null || plugin.HasItemRemovedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchItemRemovedTyped(payload);
                plugin.LegacyItemRemoved?.Invoke(payload);
            }, "item_removed", eager: false);

    internal void AttachmentChanged(AttachmentChangedPostV1 value) =>
        Deliver(value, static v => new AttachmentChangedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType, v.OldCode, v.NewCode),
            static plugin => plugin.LegacyAttachmentChanged is not null || plugin.HasAttachmentChangedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchAttachmentChangedTyped(payload);
                plugin.LegacyAttachmentChanged?.Invoke(payload);
            }, "attachment_changed", eager: false);

    internal void ItemUseStarted(ItemUsePostV1 value) =>
        Deliver(value, static v => new ItemUseStartedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType),
            static plugin => plugin.LegacyItemUseStarted is not null || plugin.HasItemUseStartedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchItemUseStartedTyped(payload);
                plugin.LegacyItemUseStarted?.Invoke(payload);
            }, "item_use_started", eager: false);

    internal void ItemUseActivated(ItemUsePostV1 value) =>
        Deliver(value, static v => new ItemUseActivatedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType),
            static plugin => plugin.LegacyItemUseActivated is not null || plugin.HasItemUseActivatedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchItemUseActivatedTyped(payload);
                plugin.LegacyItemUseActivated?.Invoke(payload);
            }, "item_use_activated", eager: false);

    internal void ItemUseCancelled(ItemUsePostV1 value) =>
        Deliver(value, static v => new ItemUseCancelledEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType),
            static plugin => plugin.LegacyItemUseCancelled is not null || plugin.HasItemUseCancelledSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchItemUseCancelledTyped(payload);
                plugin.LegacyItemUseCancelled?.Invoke(payload);
            }, "item_use_cancelled", eager: false);

    internal void ReloadStarted(ReloadPostV1 value) =>
        Deliver(value, static v => new ReloadStartedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType, v.Unloading != 0),
            static plugin => plugin.LegacyReloadStarted is not null || plugin.HasReloadStartedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchReloadStartedTyped(payload);
                plugin.LegacyReloadStarted?.Invoke(payload);
            }, "reload_started", eager: false);

    internal void ReloadCompleted(ReloadPostV1 value) =>
        Deliver(value, static v => new ReloadCompletedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType, v.Unloading != 0),
            static plugin => plugin.LegacyReloadCompleted is not null || plugin.HasReloadCompletedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchReloadCompletedTyped(payload);
                plugin.LegacyReloadCompleted?.Invoke(payload);
            }, "reload_completed", eager: false);

    internal void ReloadCancelled(ReloadPostV1 value) =>
        Deliver(value, static v => new ReloadCancelledEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType, v.Unloading != 0),
            static plugin => plugin.LegacyReloadCancelled is not null || plugin.HasReloadCancelledSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchReloadCancelledTyped(payload);
                plugin.LegacyReloadCancelled?.Invoke(payload);
            }, "reload_cancelled", eager: false);

    internal void Scp914Activated(SLForge.Greenfield.Wire.Scp914Activated value) =>
        Deliver(value, static v => new Scp914ActivatedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation, (Scp914Setting)v.Setting),
            static plugin => plugin.LegacyScp914Activated is not null || plugin.HasScp914ActivatedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchScp914ActivatedTyped(payload);
                plugin.LegacyScp914Activated?.Invoke(payload);
            }, "scp914_activated", eager: false);

    internal void Scp914KnobChanged(SLForge.Greenfield.Wire.Scp914KnobChanged value) =>
        Deliver(value, static v => new Scp914KnobChangedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation, (Scp914Setting)v.Previous, (Scp914Setting)v.Current),
            static plugin => plugin.LegacyScp914KnobChanged is not null || plugin.HasScp914KnobChangedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchScp914KnobChangedTyped(payload);
                plugin.LegacyScp914KnobChanged?.Invoke(payload);
            }, "scp914_knob_changed", eager: false);

    internal void Scp914CycleCompleted(SLForge.Greenfield.Wire.Scp914CycleCompleted value) =>
        Deliver(value, static v => new Scp914CycleCompletedEvent(v.ConnectionId == -1 ? null : new PlayerIncarnationIdentity(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation), (Scp914Setting)v.Setting, v.Mode),
            static plugin => plugin.LegacyScp914CycleCompleted is not null || plugin.HasScp914CycleCompletedSubscribers,
            static (plugin, payload) =>
            {
                plugin.DispatchScp914CycleCompletedTyped(payload);
                plugin.LegacyScp914CycleCompleted?.Invoke(payload);
            }, "scp914_cycle_completed", eager: false);

    internal void PlayerAdded(PlayerEvent value) =>
        Deliver(value, static v => v,
            static plugin => plugin.LegacyPlayerAdded is not null || plugin.HasPlayerSubscribers(1),
            static (plugin, player) =>
            {
                plugin.DispatchPlayerTyped(1, player);
                plugin.LegacyPlayerAdded?.Invoke(player);
            }, "player_added", eager: false);

    internal void PlayerJoined(PlayerEvent value) =>
        Deliver(value, static v => v,
            static plugin => plugin.LegacyPlayerJoined is not null || plugin.HasPlayerSubscribers(2),
            static (plugin, player) =>
            {
                plugin.DispatchPlayerTyped(2, player);
                plugin.LegacyPlayerJoined?.Invoke(player);
            }, "player_joined", eager: false);

    internal void RoundStarted(int playersSpawned) =>
        Deliver(playersSpawned, static s => new RoundStartedEvent(s),
            static plugin => plugin.LegacyRoundStarted is not null || plugin.HasRoundStartedSubscribers,
            static (plugin, value) =>
            {
                plugin.DispatchRoundStartedTyped(value);
                plugin.LegacyRoundStarted?.Invoke(value);
            },
            "round_started", eager: false);

    internal void RoundEnded(RoundWinner winner) =>
        Deliver(winner, static s => new RoundEndedEvent(s),
            static plugin => plugin.LegacyRoundEnded is not null || plugin.HasRoundEndedSubscribers,
            static (plugin, value) =>
            {
                plugin.DispatchRoundEndedTyped(value);
                plugin.LegacyRoundEnded?.Invoke(value);
            },
            "round_ended", eager: false);

    internal void RoundRestarted() =>
        Deliver(0, static _ => new RoundRestartedEvent(),
            static plugin => plugin.LegacyRoundRestarted is not null || plugin.HasRoundRestartedSubscribers,
            static (plugin, value) =>
            {
                plugin.DispatchRoundRestartedTyped(value);
                plugin.LegacyRoundRestarted?.Invoke(value);
            },
            "round_restarted", eager: false);

    internal bool ConnectionOpening(int connection, bool cancelled)
    {
        const string operation = "connection_opening";
        using var active = plugins.EnterCallbacks();
        for (int i = 0, count = active.Count; i < count; i++)
        {
            ActivePlugin<Plugin> item = active[i];
            var plugin = item.Instance;
            var legacy = plugin.LegacyConnectionOpening;
            if (legacy is null && !plugin.HasConnectionOpeningSubscribers) continue;
            var args = new ConnectionOpeningEvent(connection, cancelled);
            long started = Stopwatch.GetTimestamp();
            object? previous = SlForgeNative.SubscriptionTag;
            try
            {
                SlForgeNative.SubscriptionTag = item.Owner;
                plugin.DispatchConnectionOpeningTyped(args);
                if (legacy is not null)
                {
                    bool accepted = args.IsCancelled;
                    try { legacy(args); }
                    catch (Exception error)
                    {
                        args.RestoreState(accepted);
                        try { recordFailure(item.Owner.Id, operation, error); }
                        catch (Exception) { }
                    }
                }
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
            var legacy = plugin.LegacyBeforeCustomEffectApplied;
            if (legacy is null && !plugin.HasBeforeCustomEffectAppliedSubscribers) continue;
            var args = new BeforeCustomEffectAppliedEvent(owner.ConnectionId, owner.NetId, owner.PlayerId,
                owner.Incarnation, typeId, staged.Intensity, staged.Duration, staged.HealPerSec, staged.Cancelled != 0);
            long started = Stopwatch.GetTimestamp();
            object? previous = SlForgeNative.SubscriptionTag;
            try
            {
                SlForgeNative.SubscriptionTag = item.Owner;
                plugin.DispatchBeforeCustomEffectAppliedTyped(args);
                if (legacy is not null)
                {
                    var prior = (args.Intensity, args.DurationSeconds, args.HealPerSecond, args.IsCancelled);
                    try { legacy(args); }
                    catch (Exception error)
                    {
                        args.RestoreState(prior.Intensity, prior.DurationSeconds, prior.HealPerSecond, prior.IsCancelled);
                        try { recordFailure(item.Owner.Id, operation, error); }
                        catch (Exception) { }
                    }
                }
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
        Deliver(value, static v => v, static p => p.LegacyRoleChanged is not null || p.HasRoleChangedSubscribers,
            static (p, v) => { p.DispatchRoleChangedTyped(v); p.LegacyRoleChanged?.Invoke(v); },
            "role_changed", eager: false);

    internal void PlayerDied(PlayerDiedEvent value) =>
        Deliver(value, static v => v, static p => p.LegacyPlayerDied is not null || p.HasDiedSubscribers,
            static (p, v) => { p.DispatchDiedTyped(v); p.LegacyPlayerDied?.Invoke(v); },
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
