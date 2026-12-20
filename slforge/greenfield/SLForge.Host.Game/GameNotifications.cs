using System.Diagnostics;
using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Plugin;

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
