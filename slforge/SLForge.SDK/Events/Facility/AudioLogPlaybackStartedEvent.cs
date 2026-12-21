namespace SLForge.SDK.Events;

/// <summary>A stock audio log began a new playback (after-only). Does not fire for late-join replay.</summary>
public sealed class AudioLogPlaybackStartedEvent
{
    /// <summary>The audio log's network ID, scoped to the current facility.</summary>
    public uint AudioLogNetId { get; }

    internal AudioLogPlaybackStartedEvent(uint audioLogNetId)
    {
        ArgumentOutOfRangeException.ThrowIfZero(audioLogNetId);
        AudioLogNetId = audioLogNetId;
    }
}
