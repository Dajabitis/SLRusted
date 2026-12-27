namespace SLForge.SDK.World;

/// <summary>How far a connection has come.</summary>
public enum ConnectionState
{
    /// <summary>There is none of this number.</summary>
    Gone,
    /// <summary>A plugin keeps it waiting, see <see cref="Events.PlayerSubscriptions.Authenticating"/>.</summary>
    Waiting,
    /// <summary>It is let in and loads the game.</summary>
    Loading,
    Ready,
}

/// <summary>Server-wide access at a live owner-command boundary. Not a second game state.</summary>
public static class Server
{
    /// <summary>Current hubs, including the host and players not ready yet, excluding dummies.
    /// This does not imply authentication. Each access captures a new snapshot.</summary>
    public static IReadOnlyList<Player> Players => Player.List;

    /// <summary>How many players take a slot, also while they load. Compare it with <see cref="MaxPlayers"/>.
    /// Unlike <see cref="Players"/> it leaves out the host, and dummies as well.</summary>
    public static int PlayerCount => SlForgeGame.ServerPlayers();

    /// <summary>How many players fit in, <c>max_players</c> of the config.</summary>
    public static int MaxPlayers => SlForgeGame.ServerSlots();

    public static ConnectionState GetConnectionState(int connectionId) => SlForgeGame.StateOfConnection(connectionId);

    /// <summary>Ends a connection, with a reason on their screen. False when there is none.</summary>
    public static bool TryDisconnect(int connectionId, string reason)
    {
        ArgumentNullException.ThrowIfNull(reason);
        return SlForgeGame.NewcomerAnswer(connectionId, reason);
    }

    /// <summary>Runs a line as if it was typed in the server console, right after this frame. The answer goes to the console.</summary>
    public static bool TryRunCommand(string line) => SlForgeGame.ServerCommand(line);

    public static bool TryBroadcast(string text, float seconds = 5f, BroadcastFlags flags = BroadcastFlags.Normal) =>
        Broadcasts.TrySend(text, seconds, flags);

    public static void Broadcast(string text, float seconds = 5f, BroadcastFlags flags = BroadcastFlags.Normal) =>
        Broadcasts.Send(text, seconds, flags);
}
