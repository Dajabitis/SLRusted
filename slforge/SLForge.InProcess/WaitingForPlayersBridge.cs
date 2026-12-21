using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.SDK.Events;

namespace SLForge.InProcess;

public static unsafe partial class EntryPoint
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostWaitingForPlayersEnteredV1(ulong sceneId)
    {
        if (sceneId == 0) return 1;
        try
        {
            (manager ?? throw new InvalidOperationException("Host is not started"))
                .WaitingForPlayersEntered(sceneId);
            return 0;
        }
        catch (Exception) { return 2; }
    }
}

sealed unsafe partial class PluginManager
{
    internal void WaitingForPlayersEntered(ulong sceneId)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            WaitingForPlayersEnteredEvent? args = null;
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.Instance.EventChannels.WaitingForPlayersEnteredChannel.HasSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                        item.Instance.EventChannels.WaitingForPlayersEnteredChannel.Publish(
                            args ??= new WaitingForPlayersEnteredEvent(sceneId));
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} lobby entry: {error}"); }
                finally { Measure(id, "waiting_for_players_entered", started); }
            }
        }
        finally { dispatchDepth--; }
    }
}
