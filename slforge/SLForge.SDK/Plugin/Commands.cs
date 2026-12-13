using SLForge.SDK.Events;

namespace SLForge.SDK.Plugin;

/// <summary>Where a plugin command was invoked from.</summary>
public enum CommandSenderKind
{
    ServerConsole = 0,
    RemoteAdmin = 1,
    Query = 2,
    ClientConsole = 3,
}

/// <summary>
/// One plugin command invocation. Live Game API is unavailable while the handler runs;
/// resolve the sender with <see cref="TryGetPlayer"/> from an owner command instead
/// (for example queued through <c>RunOnServerAsync</c>), which re-checks the incarnation.
/// Return a response string to print it to the sender, or null for no output.
/// Built-in server commands always win: plugin commands only run for names the
/// server does not already have, on every command surface (server console does not
/// take a leading '/', Remote Admin takes the bare name, client console is bare too).
/// </summary>
public sealed class PluginCommandContext
{
    internal PluginCommandContext(string name, IReadOnlyList<string> args,
        CommandSenderKind senderKind, int? connectionId, ulong playerIncarnation, ulong permissions = 0)
    {
        Name = name;
        Args = args;
        SenderKind = senderKind;
        ConnectionId = connectionId;
        PlayerIncarnation = playerIncarnation;
        Permissions = permissions;
    }

    /// <summary>Command name exactly as typed by the sender.</summary>
    public string Name { get; }
    /// <summary>Arguments after the name, split by the server's query splitter.</summary>
    public IReadOnlyList<string> Args { get; }
    public CommandSenderKind SenderKind { get; }
    /// <summary>Player connection for player senders; null for console/query senders.</summary>
    public int? ConnectionId { get; }
    /// <summary>Session incarnation for player senders; 0 otherwise.</summary>
    public ulong PlayerIncarnation { get; }

    /// <summary>Effective permission mask of the sender (console = all bits).</summary>
    public ulong Permissions { get; }

    /// <summary>
    /// Sender incarnation as a resolvable identity (NetId/PlayerId unknown here);
    /// null for console/query senders.
    /// </summary>
    public PlayerIncarnationIdentity? IncarnationIdentity =>
        ConnectionId is null ? null : new(ConnectionId.Value, 0, 0, PlayerIncarnation);

    /// <summary>Resolves the sending player, requiring owner-command context and a matching incarnation.
    /// Returns false for non-player senders and when the player is gone or reused (out is default);
    /// context and native errors throw.</summary>
    public bool TryGetPlayer(out Player player)
    {
        if (IncarnationIdentity is not { } identity)
        {
            player = default;
            return false;
        }
        return identity.TryResolve(out player);
    }

    /// <summary>Resolves the sending player; throws when the sender is not a player or no longer resolves.</summary>
    public Player GetPlayer() => TryGetPlayer(out var player) ? player
        : ConnectionId is null
            ? throw new InvalidOperationException("Command sender is not a player (console or query)")
            : throw new GameEntityUnavailableException("Command sender is no longer the player who invoked it");
}

/// <summary>Plugin command registration, bound to the plugin instance/generation.</summary>
public interface IPluginCommands
{
    /// <summary>
    /// Registers a command. Names are matched case-insensitively and must be a single
    /// token of at most 64 characters with no whitespace or control characters and
    /// not starting with '/', '!', '@' or '$'. Registering the same name twice in one
    /// plugin throws. The returned token unregisters; everything is also removed on
    /// unload/reload. Across plugins, the first loaded plugin claiming a name wins.
    /// <paramref name="permission"/> is a built-in Remote Admin permission name
    /// (for example "KickingAndShortTermBanning" or "Broadcasting", matched
    /// ASCII-case-insensitively); senders without that bit — including
    /// client-console players — are denied before the handler runs.
    /// Without a permission the command is callable by any sender on every
    /// surface, including the client console: set one for admin commands.
    /// Unknown permission names fail closed.
    /// </summary>
    IDisposable Register(string name, Func<PluginCommandContext, string?> handler, string? permission = null);

    /// <summary>Registers a command plus aliases under the same rules as <see cref="Register(string, Func{PluginCommandContext, string}, string)"/>.</summary>
    IDisposable Register(string name, IEnumerable<string> aliases, Func<PluginCommandContext, string?> handler, string? permission = null);
}

internal sealed class PluginCommandRegistry : IPluginCommands
{
    readonly object gate = new();
    readonly List<Entry> entries = new();
    bool stopped;

    sealed record Entry(string[] Names, Func<PluginCommandContext, string?> Handler, string? Permission);

    static string Normalize(string name)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(name);
        if (name.Length > 64 || name.Any(char.IsWhiteSpace) || name.Any(char.IsControl) ||
            name[0] is '/' or '!' or '@' or '$')
            throw new ArgumentException($"Invalid command name '{name}'", nameof(name));
        return name.ToLowerInvariant();
    }

    public IDisposable Register(string name, Func<PluginCommandContext, string?> handler, string? permission = null) =>
        Register(name, [], handler, permission);

    public IDisposable Register(string name, IEnumerable<string> aliases, Func<PluginCommandContext, string?> handler, string? permission = null)
    {
        ArgumentNullException.ThrowIfNull(handler);
        ArgumentNullException.ThrowIfNull(aliases);
        if (permission is not null &&
            (permission.Length is 0 or > 64 || permission.Any(char.IsWhiteSpace) || permission.Any(char.IsControl)))
            throw new ArgumentException($"Invalid permission name '{permission}'", nameof(permission));
        var names = new[] { Normalize(name) }.Concat(aliases.Select(Normalize)).Distinct().ToArray();
        Entry entry;
        lock (gate)
        {
            if (stopped) throw new ObjectDisposedException(nameof(IPluginCommands), "Plugin generation has unloaded");
            foreach (var existing in entries)
            {
                if (existing.Names.Intersect(names).Any())
                    throw new InvalidOperationException(
                        $"Command '{name}' or one of its aliases is already registered by this plugin");
            }
            entry = new Entry(names, handler, permission);
            entries.Add(entry);
        }
        return new Subscription(this, entry);
    }

    internal bool TryDispatch(PluginCommandContext context, out string? response)
    {
        Entry? entry;
        lock (gate)
        {
            entry = entries.FirstOrDefault(e =>
                e.Names.Contains(context.Name.ToLowerInvariant(), StringComparer.Ordinal));
        }
        if (entry is null)
        {
            response = null;
            return false;
        }
        response = entry.Handler(context);
        return true;
    }

    /// <summary>Permission query without invoking the handler. True when this registry claims the name.</summary>
    internal bool TryGetPermission(string name, out string? permission)
    {
        string lowered = name.ToLowerInvariant();
        lock (gate)
        {
            foreach (var entry in entries)
            {
                if (entry.Names.Contains(lowered, StringComparer.Ordinal))
                {
                    permission = entry.Permission;
                    return true;
                }
            }
        }
        permission = null;
        return false;
    }

    /// <summary>Primary names (lowercased) of all live registrations.</summary>
    internal string[] PrimaryNames()
    {
        lock (gate) return entries.Select(e => e.Names[0]).ToArray();
    }

    internal void Clear()
    {
        lock (gate)
        {
            stopped = true;
            entries.Clear();
        }
    }

    sealed class Subscription(PluginCommandRegistry owner, Entry entry) : IDisposable
    {
        public void Dispose()
        {
            lock (owner.gate) owner.entries.Remove(entry);
        }
    }
}
