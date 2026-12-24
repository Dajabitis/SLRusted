using System.Diagnostics;
using SLForge.Host.Loader;
using SLForge.NextGen.Runtime.Hosting;
using SLForge.SDK.Plugin;

namespace SLForge.Host.Game;

public sealed partial class GameNotifications
{
    private readonly PluginManager<Plugin> plugins;
    private readonly Action<string, string, long> recordCost;
    private readonly Action<string, string, Exception> recordFailure;
    private readonly ProposalOnlyBeforeDamageBridge? nextGenBeforeDamage;
    private readonly NextGenAfterDamageDispatcher? nextGenAfterDamage;

    internal GameNotifications(PluginManager<Plugin> plugins, Action<string, string, long> recordCost,
        Action<string, string, Exception> recordFailure, ProposalOnlyBeforeDamageBridge? nextGenBeforeDamage = null,
        NextGenAfterDamageDispatcher? nextGenAfterDamage = null)
    {
        this.plugins = plugins;
        this.recordCost = recordCost;
        this.recordFailure = recordFailure;
        this.nextGenBeforeDamage = nextGenBeforeDamage;
        this.nextGenAfterDamage = nextGenAfterDamage;
    }

    private void Deliver<TState, TEvent>(TState state, Func<TState, TEvent> makePayload,
        Predicate<Plugin> interested, Action<Plugin, TEvent> publish, string operation, bool eager = false)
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
