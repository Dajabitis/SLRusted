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
    internal void ConnectionOpened(ConnectionStateV1 value) =>
        Deliver(value, static row => new ConnectionEvent(row.ConnectionId),
            static plugin => plugin.EventChannels.ConnectionOpenedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.ConnectionOpenedChannel.Publish(payload), "connection_opened");

    internal void ConnectionClosed(ConnectionStateV1 value) =>
        Deliver(value, static row => new ConnectionEvent(row.ConnectionId),
            static plugin => plugin.EventChannels.ConnectionClosedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.ConnectionClosedChannel.Publish(payload), "connection_closed");

    internal void WaveSpawned(WaveSpawnedPostV1 value) =>
        Deliver(value, static v => new WaveSpawnedEvent((WaveKind)v.Wave, v.Spawned),
            static plugin => plugin.EventChannels.WaveSpawnedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.WaveSpawnedChannel.Publish(payload),
            "wave_spawned");

    internal void RoundRestartRequested(RoundRestartRequestedPostV1 value) =>
        Deliver(value, static v => new RoundRestartRequestedEvent(v.Automatic == 1),
            static plugin => plugin.EventChannels.RoundRestartRequestedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.RoundRestartRequestedChannel.Publish(payload),
            "round_restart_requested");

    internal void WaitingForPlayersEntered(WaitingForPlayersEnteredV1 value) =>
        Deliver(value, static v => new WaitingForPlayersEnteredEvent(v.SceneId),
            static plugin => plugin.EventChannels.WaitingForPlayersEnteredChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.WaitingForPlayersEnteredChannel.Publish(payload),
            "waiting_for_players_entered");

    internal void RoundStarted(int playersSpawned) =>
        Deliver(playersSpawned, static s => new RoundStartedEvent(s),
            static plugin => plugin.EventChannels.RoundStartedChannel.HasSubscribers,
            static (plugin, value) => plugin.EventChannels.RoundStartedChannel.Publish(value),
            "round_started");

    internal void RoundEnded(RoundWinner winner) =>
        Deliver(winner, static s => new RoundEndedEvent(s),
            static plugin => plugin.EventChannels.RoundEndedChannel.HasSubscribers,
            static (plugin, value) => plugin.EventChannels.RoundEndedChannel.Publish(value),
            "round_ended");

    internal void RoundRestarted() =>
        Deliver(0, static _ => new RoundRestartedEvent(),
            static plugin => plugin.EventChannels.RoundRestartedChannel.HasSubscribers,
            static (plugin, value) => plugin.EventChannels.RoundRestartedChannel.Publish(value),
            "round_restarted");

    internal bool ConnectionOpening(int connection, bool cancelled)
    {
        const string operation = "connection_opening";
        using var active = plugins.EnterCallbacks();
        for (int i = 0, count = active.Count; i < count; i++)
        {
            ActivePlugin<Plugin> item = active[i];
            var plugin = item.Instance;
            if (!plugin.EventChannels.HasConnectionOpeningSubscribers) continue;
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
}
