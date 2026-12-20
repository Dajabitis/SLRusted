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
        Action<string, string, Exception> recordFailure, GameEventInterest? interest)
    {
        Interest = interest;
        this.plugins = plugins;
        this.recordCost = recordCost;
        this.recordFailure = recordFailure;
    }

    internal GameEventInterest? Interest { get; }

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
            static (plugin, value) =>
            {
                plugin.DispatchItemPickedUpTyped(value);
                plugin.LegacyItemPickedUp?.Invoke(value);
            },
            "item_picked_up", eager: true);
    }

    internal void ItemDropped(PlayerIncarnationIdentity player, uint serial, ItemTypeId itemType,
        uint pickupNetId, ItemDropReason reason)
    {
        Deliver((player, serial, itemType, pickupNetId, reason),
            static s => new ItemDroppedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation,
                s.serial, s.itemType, s.pickupNetId, s.reason),
            static plugin => plugin.LegacyItemDropped is not null || plugin.HasItemDroppedSubscribers,
            static (plugin, value) =>
            {
                plugin.DispatchItemDroppedTyped(value);
                plugin.LegacyItemDropped?.Invoke(value);
            },
            "item_dropped", eager: false);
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
