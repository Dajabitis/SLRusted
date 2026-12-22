namespace SLForge.SDK.World;

/// <summary>CASSIE announcement queue operations.</summary>
public static class Cassie
{
    /// <summary>Queues an announcement (priority: higher plays first, ties FIFO; -1 deprioritizes like SCP terminations). Clients hear the text uppercased at playback like RA text; the queued event carries the original text. Queue is capped; a full queue returns false.</summary>
    public static bool TryEnqueue(string content, bool background = true, bool automaticSubtitles = true, float priority = 0f) =>
        SlForgeGame.CassieEnqueue(content, background, automaticSubtitles, priority);

    /// <summary>Clears the queue and silences clients with the empty payload.</summary>
    public static bool TryClear() => SlForgeGame.CassieClear();

    /// <summary>Number of announcements waiting in the queue.</summary>
    public static bool TryGetPendingCount(out int count) => SlForgeGame.TryCassiePendingCount(out count);
}
