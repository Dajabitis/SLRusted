using System.Diagnostics;
using SLForge.Host.Loader;
using SLForge.SDK.Events;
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

    public void FirearmAdsChanged(PlayerIncarnationIdentity player, ushort serial, int itemType, bool aimed)
    {
        if (player.ConnectionId < 0 || !player.IsComplete) throw new ArgumentException("Firearm ADS requires a live player identity.", nameof(player));
        Deliver(PluginNotifications.FirearmAdsChanged, (player, serial, itemType, aimed),
            static state => new FirearmAdsChangedEvent(state.player, state.serial, state.itemType, state.aimed),
            "firearm_ads_changed");
    }

    // Only for committed, subscription-only notifications whose payload is lazy in the original route.
    internal void Deliver<TState, TEvent>(PluginNotification<TEvent> notification, TState state,
        Func<TState, TEvent> makePayload, string operation)
    {
        using var active = plugins.EnterCallbacks();
        bool materialized = false;
        TEvent payload = default!;
        for (int i = 0, count = active.Count; i < count; i++)
        {
            ActivePlugin<Plugin> item = active[i];
            if (!item.Instance.HasSubscribers(notification)) continue;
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
                item.Instance.PublishNotification(notification, payload);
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
