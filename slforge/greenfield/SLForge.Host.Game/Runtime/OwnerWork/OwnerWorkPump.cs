using System.Diagnostics;
using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

namespace SLForge.Host.Game;

/// <summary>Drains the existing SDK queues, only within a live idle-owner admission.</summary>
internal sealed class OwnerWorkPump(PluginManager<Plugin> plugins,
    Action<string, string, long> recordCost, Action<string, string, Exception> recordFailure)
{
    private const string Operation = "owner_work";
    private int next;

    internal bool HasPending()
    {
        if (ActionHub.NeedsTurn || NewcomerHub.NeedsTurn || PermissionHub.NeedsTurn) return true;
        using var active = plugins.EnterCallbacks();
        for (int i = 0; i < active.Count; i++)
            if (active[i].Instance.OwnerWork.HasPending) return true;
        return false;
    }

    private void AskPlugins(Action turn)
    {
        try { turn(); }
        catch (Exception error)
        {
            try { recordFailure("<host>", "ask_plugins", error); }
            catch (Exception) { /* Diagnostics cannot stop the plugins' own work. */ }
        }
    }

    internal void Drain()
    {
        if (ActionHub.NeedsTurn) AskPlugins(ActionHub.Turn);
        if (NewcomerHub.NeedsTurn) AskPlugins(NewcomerHub.Turn);
        if (PermissionHub.NeedsTurn) AskPlugins(PermissionHub.Turn);
        using var active = plugins.EnterCallbacks();
        int count = active.Count;
        if (count == 0) return;
        long start = Stopwatch.GetTimestamp();
        int executed = 0, idle = 0;
        while (executed < 8 && idle < count && Stopwatch.GetElapsedTime(start).TotalMilliseconds < 0.5)
        {
            int index = next % count;
            next = (index + 1) % count;
            var plugin = active[index];
            long started = Stopwatch.GetTimestamp();
            object? previous = SlForgeNative.SubscriptionTag;
            Exception? error;
            bool ran;
            try
            {
                SlForgeNative.SubscriptionTag = plugin.Owner;
                ran = plugin.Instance.OwnerWork.DrainOne(out error);
            }
            finally { SlForgeNative.SubscriptionTag = previous; }

            if (!ran) { idle++; continue; }
            executed++;
            idle = 0;
            if (error is not null)
            {
                try { recordFailure(plugin.Owner.Id, Operation, error); }
                catch (Exception) { /* Diagnostics cannot stop neighboring plugins. */ }
            }
            try { recordCost(plugin.Owner.Id, Operation, started); }
            catch (Exception) { /* Timing is best effort. */ }
        }
    }
}
