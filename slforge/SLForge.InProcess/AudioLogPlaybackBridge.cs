using SLForge.SDK.Events;

namespace SLForge.InProcess;

sealed unsafe partial class PluginManager
{
    internal void AudioLogPlaybackStarted(uint audioLogNetId)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            AudioLogPlaybackStartedEvent? args = null;
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.Instance.EventChannels.AudioLogPlaybackStartedChannel.HasSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                        item.Instance.EventChannels.AudioLogPlaybackStartedChannel.Publish(
                            args ??= new AudioLogPlaybackStartedEvent(audioLogNetId));
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} audio log playback: {error}"); }
                finally { Measure(id, "audio_log_playback_started", started); }
            }
        }
        finally { dispatchDepth--; }
    }
}
