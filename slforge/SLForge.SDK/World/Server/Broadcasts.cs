namespace SLForge.SDK.World;

/// <summary>
/// Top-of-screen broadcast banners (the game's <c>Broadcast</c> component on the host
/// player). Text is plain message text; rich-text tags are closed by the server
/// reply path like other command output, so do not rely on formatting markup.
/// Duration is fractional seconds, rounded up, 0..3600.
/// </summary>
public static class Broadcasts
{
    /// <summary>Shows a banner to everyone. False when the host rejects it.</summary>
    public static bool TrySend(string text, float seconds = 5f, BroadcastFlags flags = BroadcastFlags.Normal) =>
        SlForgeGame.Broadcast(text, seconds, flags);

    public static void Send(string text, float seconds = 5f, BroadcastFlags flags = BroadcastFlags.Normal)
    {
        if (!TrySend(text, seconds, flags))
            throw new GameEntityUnavailableException("Broadcast could not be sent");
    }
}
