namespace SLForge.SDK.World;

/// <summary>Server-wide access at a live owner-command boundary. Not a second game state.</summary>
public static class Server
{
    /// <summary>Current hubs, including the host and players not ready yet, excluding dummies.
    /// This does not imply authentication. Each access captures a new snapshot.</summary>
    public static IReadOnlyList<Player> Players => Player.List;

    /// <summary>Count-only host probe with the same inclusion rules as Players.</summary>
    public static int PlayerCount => Features.Players.Players.Count;

    /// <summary>Runs a line as if it was typed in the server console, right after this frame. The answer goes to the console.</summary>
    public static bool TryRunCommand(string line) => SlForgeGame.ServerCommand(line);

    public static bool TryBroadcast(string text, float seconds = 5f, BroadcastFlags flags = BroadcastFlags.Normal) =>
        Broadcasts.TrySend(text, seconds, flags);

    public static void Broadcast(string text, float seconds = 5f, BroadcastFlags flags = BroadcastFlags.Normal) =>
        Broadcasts.Send(text, seconds, flags);
}
