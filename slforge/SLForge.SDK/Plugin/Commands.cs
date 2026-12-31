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
/// One plugin command invocation. Handlers run on the server thread with the live game available.
/// Both sender resolvers re-check the sender's incarnation, so a queued handler never gets another player.
/// Return a response string to print it to the sender, or null for no output.
/// Built-in server commands always win: plugin commands only run for names the
/// server does not already have, on every command surface (server console does not
/// take a leading '/', Remote Admin takes the bare name, client console is bare too).
/// </summary>
public sealed class PluginCommandContext : CommandSystem.ICommandSender
{
    internal PluginCommandContext(string name, IReadOnlyList<string> args,
        CommandSenderKind senderKind, int? connectionId, ulong playerIncarnation, ulong permissions = 0)
    {
        ArgumentNullException.ThrowIfNull(args);
        Name = name;
        var copy = new string[args.Count];
        for (int i = 0; i < copy.Length; i++) copy[i] = args[i];
        Args = Array.AsReadOnly(copy);
        SenderKind = senderKind;
        ConnectionId = connectionId;
        PlayerIncarnation = playerIncarnation;
        Permissions = permissions;
    }

    /// <summary>Command name exactly as typed by the sender.</summary>
    public string Name { get; }
    /// <summary>Immutable argument copy after the name, split by the server's query splitter.</summary>
    public IReadOnlyList<string> Args { get; }
    public CommandSenderKind SenderKind { get; }
    /// <summary>Player connection for player senders; null for console/query senders.</summary>
    public int? ConnectionId { get; }
    /// <summary>Session incarnation for player senders; 0 otherwise.</summary>
    public ulong PlayerIncarnation { get; }

    /// <summary>Effective permission mask of the sender (console = all bits).</summary>
    public ulong Permissions { get; }

    /// <summary>True when the sender has a plugin's permission, such as "myplugin.heal". The server console has all of
    /// them, and so has a query client with every Remote Admin permission. A player has those of the
    /// server's <c>perm</c> command; one who has left has none.</summary>
    public bool HasPermission(string permission) => ConnectionId is null
        ? Permissions == ulong.MaxValue
        : TryGetPlayer(out var player) && player.HasPermission(permission);

    internal Func<int, ulong, SLForge.SDK.Features.Players.PlayerIdentity?>? ScopedSenderResolver { private get; set; }

    /// <summary>Copies the sender identity when Greenfield offers scoped sender resolution.
    /// Returns false for an unsupported resolver, a non-player sender or a stale incarnation.
    /// Calling an offered resolver outside its published owner scope can throw. The result is not a live player.</summary>
    public bool TryGetScopedSenderIdentity(out SLForge.SDK.Features.Players.PlayerIdentity identity)
    {
        identity = default;
        if (ConnectionId is not int connection || PlayerIncarnation == 0 ||
            ScopedSenderResolver?.Invoke(connection, PlayerIncarnation) is not { } current)
            return false;
        identity = current;
        return true;
    }

    /// <summary>
    /// Sender incarnation as a resolvable identity (NetId/PlayerId unknown here);
    /// null for console/query senders.
    /// </summary>
    public PlayerIncarnationIdentity? IncarnationIdentity =>
        ConnectionId is null ? null : new(ConnectionId.Value, 0, 0, PlayerIncarnation);

    /// <summary>Set when the reply is an error; the server shows it as one.</summary>
    internal bool Failed { get; set; }

    /// <summary>Nickname of the player who ran the command, or "Server" for the console and query clients.</summary>
    public string SenderName => TryGetPlayer(out var player) ? player.Nickname : "Server";

    string CommandSystem.ICommandSender.LogName => SenderName;

    /// <summary>The live player who ran the command. False for the console, query clients and a player
    /// who has left; throws outside a command or owner work.</summary>
    public bool TryGetPlayer(out Player player)
    {
        if (IncarnationIdentity is not { } identity)
        {
            player = default;
            return false;
        }
        return identity.TryResolve(out player);
    }

    /// <summary>The live player who ran the command; throws if there is none.</summary>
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
    /// (matched ASCII-case-insensitively) or an explicit custom name evaluated by
    /// the host. Senders without the required grant are denied before dispatch,
    /// including client-console players. Without a permission the command is callable by any
    /// sender on every surface, including the client console: use
    /// <see cref="AdminCommandExtensions.RegisterAdmin"/> or
    /// <see cref="AdminCommandExtensions.RegisterPublic"/> to make that choice explicit.
    /// </summary>
    IDisposable Register(string name, Func<PluginCommandContext, string?> handler, string? permission = null);

    /// <summary>Registers a command plus aliases under the same rules as <see cref="Register(string, Func{PluginCommandContext, string}, string)"/>.</summary>
    IDisposable Register(string name, IEnumerable<string> aliases, Func<PluginCommandContext, string?> handler, string? permission = null);

    /// <summary>Registers a command object, as the <see cref="CommandSystem.CommandHandlerAttribute"/> does
    /// for a class.</summary>
    /// <param name="handlers">Where it is available: <see cref="CommandSystem.RemoteAdminCommandHandler"/>,
    /// <see cref="CommandSystem.ClientCommandHandler"/> or <see cref="CommandSystem.GameConsoleCommandHandler"/>.</param>
    IDisposable Register(CommandSystem.ICommand command, params Type[] handlers);

    /// <summary>
    /// Registers a command whose handler runs on the plugin's owner queue. Dispatch
    /// returns "Queued." without running the handler inline; a stopped generation or full
    /// queue rejects the invocation. The handler receives an immutable context copy.
    /// A queued callback can only use the gameplay capabilities offered by its host:
    /// <see cref="PluginCommandContext.TryGetPlayer"/> for Named's live sender, or
    /// <see cref="PluginCommandContext.TryGetScopedSenderIdentity"/> for Greenfield's copied identity.
    /// Pass a built-in permission name, or explicitly pass null for public access.
    /// Prefer <see cref="AdminCommandExtensions.RegisterQueuedAdmin"/> or
    /// <see cref="AdminCommandExtensions.RegisterPublicQueued"/> to express this policy.
    /// Other registration and permission rules match <see cref="Register(string, Func{PluginCommandContext, string}, string)"/>.
    /// </summary>
    IDisposable RegisterQueued(string name, Action<PluginCommandContext> handler, string? permission);

    /// <summary>Registers a queued command plus aliases under the same rules as <see cref="RegisterQueued(string, Action{PluginCommandContext}, string)"/>.</summary>
    IDisposable RegisterQueued(string name, IEnumerable<string> aliases, Action<PluginCommandContext> handler, string? permission);
}

internal sealed record PluginCommandDescription(string Name, string[] Aliases, string Description, string[]? Usage);

internal sealed class PluginCommandRegistry : IPluginCommands
{
    readonly object gate = new();
    readonly Dictionary<string, Entry> byName = new(StringComparer.Ordinal);
    readonly List<Entry> ordered = new();
    readonly Func<Action, bool> enqueue;
    bool stopped;
    long nextClaim;

    internal PluginCommandRegistry(Func<Action, bool> enqueue) => this.enqueue = enqueue;

    sealed record Entry(long Claim, string Primary, string[] Names, Func<PluginCommandContext, string?> Handler, string? Permission,
        Func<CommandSenderKind, bool>? Accepts = null, CommandSystem.ICommand? Command = null);

    static string Normalize(string name)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(name);
        if (name.Length > 64 || name.Any(char.IsWhiteSpace) || name.Any(char.IsControl) ||
            name[0] is '/' or '!' or '@' or '$')
            throw new ArgumentException($"Invalid command name '{name}'", nameof(name));
        return name.ToLowerInvariant();
    }

    static string? NormalizePermission(string? permission, bool builtInOnly)
    {
        if (permission is null) return null;
        if (AdminPermission.TryParse(permission, out var known)) return known.Name;
        if (builtInOnly || permission.Length is 0 or > 64 ||
            permission.Any(char.IsWhiteSpace) || permission.Any(char.IsControl))
            throw new ArgumentException($"Invalid command permission '{permission}'", nameof(permission));
        // Existing string registrations may specify custom native permission
        // names. Preserve the explicit name; never downgrade it to public.
        return permission;
    }

    public IDisposable Register(string name, Func<PluginCommandContext, string?> handler, string? permission = null) =>
        RegisterCore(name, [], handler, permission, builtInOnly: false);

    public IDisposable Register(string name, IEnumerable<string> aliases, Func<PluginCommandContext, string?> handler, string? permission = null) =>
        RegisterCore(name, aliases, handler, permission, builtInOnly: false);

    public IDisposable RegisterQueued(string name, Action<PluginCommandContext> handler, string? permission) =>
        RegisterCore(name, [], QueueHandler(handler), permission, builtInOnly: true);

    public IDisposable RegisterQueued(string name, IEnumerable<string> aliases, Action<PluginCommandContext> handler, string? permission) =>
        RegisterCore(name, aliases, QueueHandler(handler), permission, builtInOnly: true);

    /// <summary>Registers the <see cref="CommandSystem.CommandHandlerAttribute"/> classes among these types.</summary>
    internal void RegisterHandlers(IEnumerable<Type> types)
    {
        foreach (var loaded in CommandSystem.CommandLoader.Load(types)) Register(loaded);
    }

    public IDisposable Register(CommandSystem.ICommand command, params Type[] handlers)
    {
        ArgumentNullException.ThrowIfNull(command);
        return Register(CommandSystem.CommandLoader.Place(command, handlers));
    }

    IDisposable Register(CommandSystem.CommandLoader.Loaded loaded) =>
        RegisterCore(loaded.Command.Command, loaded.Command.Aliases ?? [], context =>
        {
            context.Failed = !loaded.Command.Execute(context.Args.ToArray(), context, out var response);
            return response;
        }, null, builtInOnly: false, loaded.Accepts, loaded.Command);

    Func<PluginCommandContext, string?> QueueHandler(Action<PluginCommandContext> handler)
    {
        ArgumentNullException.ThrowIfNull(handler);
        string? method = MethodCosts.NameOf(handler);
        void Run(PluginCommandContext context)
        {
            using (MethodCosts.Measure(method)) handler(context);
        }
        return context => enqueue(() => Run(context))
            ? "Queued."
            : "Command queue is unavailable; try again later.";
    }

    IDisposable RegisterCore(string name, IEnumerable<string> aliases,
        Func<PluginCommandContext, string?> handler, string? permission, bool builtInOnly,
        Func<CommandSenderKind, bool>? accepts = null, CommandSystem.ICommand? command = null)
    {
        ArgumentNullException.ThrowIfNull(handler);
        ArgumentNullException.ThrowIfNull(aliases);
        string? normalizedPermission = NormalizePermission(permission, builtInOnly);
        var primary = Normalize(name);
        var names = new List<string> { primary };
        foreach (var alias in aliases)
        {
            var normalized = Normalize(alias);
            if (!names.Contains(normalized, StringComparer.Ordinal)) names.Add(normalized);
        }

        var nameArray = names.ToArray();
        Entry entry;
        lock (gate)
        {
            if (stopped) throw new ObjectDisposedException(nameof(IPluginCommands), "Plugin generation has unloaded");
            foreach (var key in nameArray)
                if (byName.ContainsKey(key))
                    throw new InvalidOperationException(
                        $"Command '{name}' or one of its aliases is already registered by this plugin");
            entry = new Entry(checked(++nextClaim), primary, nameArray, handler, normalizedPermission, accepts, command);
            foreach (var key in nameArray) byName.Add(key, entry);
            ordered.Add(entry);
        }
        return new Subscription(this, entry);
    }

    internal bool TryDispatch(PluginCommandContext context, long? requiredClaim, out string? response)
    {
        Entry? entry;
        lock (gate) byName.TryGetValue(context.Name.ToLowerInvariant(), out entry);
        if (entry is null || (requiredClaim is long expected && entry.Claim != expected))
        {
            response = null;
            return false;
        }
        // Of a command class the handler is the SDK's own.
        string? method = !PluginCosts.IsMeasured ? null
            : entry.Command is { } command ? MethodCosts.NameOf(command.GetType(), nameof(command.Execute))
            : MethodCosts.NameOf(entry.Handler);
        using (MethodCosts.Measure(method)) response = entry.Handler(context);
        return true;
    }

    /// <summary>Permission query without invoking the handler. True when this registry claims the name.</summary>
    internal bool TryGetPermission(string name, out string? permission) =>
        TryGetClaim(name, null, out _, out permission);

    /// <param name="sender">Skips commands that are not available there; null matches any.</param>
    internal bool TryGetClaim(string name, CommandSenderKind? sender, out long claim, out string? permission)
    {
        lock (gate)
        {
            if (byName.TryGetValue(name.ToLowerInvariant(), out var entry) &&
                (sender is not { } kind || entry.Accepts is null || entry.Accepts(kind)))
            {
                claim = entry.Claim;
                permission = entry.Permission;
                return true;
            }
        }
        claim = 0;
        permission = null;
        return false;
    }

    /// <summary>Primary names (lowercased) of all live registrations in registration order.</summary>
    internal string[] PrimaryNames()
    {
        lock (gate)
        {
            var names = new string[ordered.Count];
            for (int i = 0; i < names.Length; i++) names[i] = ordered[i].Primary;
            return names;
        }
    }

    /// <summary>What the Remote Admin suggestions show, in registration order.</summary>
    internal PluginCommandDescription[] DescribeRemoteAdmin()
    {
        lock (gate)
            return ordered.Where(entry => entry.Accepts?.Invoke(CommandSenderKind.RemoteAdmin) ?? true)
                .Select(entry => new PluginCommandDescription(entry.Primary, entry.Names[1..],
                    entry.Command?.Description ?? "", (entry.Command as CommandSystem.IUsageProvider)?.Usage))
                .ToArray();
    }

    internal void Clear()
    {
        lock (gate)
        {
            stopped = true;
            byName.Clear();
            ordered.Clear();
        }
    }

    void Remove(Entry entry)
    {
        lock (gate)
        {
            if (!ordered.Remove(entry)) return;
            foreach (var name in entry.Names)
                if (byName.TryGetValue(name, out var current) && ReferenceEquals(current, entry))
                    byName.Remove(name);
        }
    }

    sealed class Subscription(PluginCommandRegistry owner, Entry entry) : IDisposable
    {
        public void Dispose() => owner.Remove(entry);
    }
}
