using System.Reflection;
using SLForge.SDK.Plugin;

// The names follow the game's CommandSystem, so commands are written as in LabAPI and EXILED plugins.
namespace CommandSystem;

/// <summary>A command. Give the class a <see cref="CommandHandlerAttribute"/> and SLForge registers it.
/// It needs a public constructor without parameters.</summary>
public interface ICommand
{
    /// <summary>One word, without '/' or '.'.</summary>
    string Command { get; }
    string[] Aliases { get; }
    string Description { get; }

    /// <summary>Runs on the server thread with the live game. The sender sees the response, as an error
    /// when this returns false. Check permissions here with <c>sender.CheckPermission</c>.</summary>
    /// <param name="arguments">What was typed after the command name.</param>
    bool Execute(ArraySegment<string> arguments, ICommandSender sender, out string response);
}

/// <summary>Optional for an <see cref="ICommand"/>: the arguments the Remote Admin suggestions show.</summary>
public interface IUsageProvider
{
    /// <summary>One entry per argument. The client knows <c>%player%</c>, <c>%role%</c>, <c>%door%</c>
    /// and <c>%item%</c> and fills in the choices.</summary>
    string[] Usage { get; }
}

/// <summary>Who ran a command. <c>Player.TryGet(sender, out var player)</c> gives the live player.</summary>
public interface ICommandSender
{
    /// <summary>The player's nickname, or "Server".</summary>
    string LogName { get; }
}

/// <summary>Where a command is available: one of the handler types below, or a <see cref="ParentCommand"/>
/// to make it a subcommand. Can be repeated.</summary>
[AttributeUsage(AttributeTargets.Class, AllowMultiple = true, Inherited = false)]
public sealed class CommandHandlerAttribute(Type type) : Attribute
{
    public Type Type { get; } = type;
}

/// <summary>The Remote Admin panel, "/command" in the server console and query clients.</summary>
public sealed class RemoteAdminCommandHandler { private RemoteAdminCommandHandler() { } }
/// <summary>".command" in the player's own console. Every player can use it.</summary>
public sealed class ClientCommandHandler { private ClientCommandHandler() { } }
/// <summary>The server console.</summary>
public sealed class GameConsoleCommandHandler { private GameConsoleCommandHandler() { } }

/// <summary>A command with subcommands, such as "fun grenade".</summary>
public abstract class ParentCommand : ICommand
{
    readonly Dictionary<string, ICommand> byName = new(StringComparer.OrdinalIgnoreCase);
    readonly List<ICommand> commands = [];

    public abstract string Command { get; }
    public abstract string[] Aliases { get; }
    public abstract string Description { get; }

    /// <summary>The subcommands, in registration order.</summary>
    public IReadOnlyList<ICommand> AllCommands => commands;

    /// <summary>Calls <see cref="RegisterCommand"/> for each subcommand. SLForge calls this unless the
    /// constructor already did. Classes with <c>[CommandHandler(typeof(ThisParent))]</c> are added too.</summary>
    public virtual void LoadGeneratedCommands() { }

    /// <summary>Runs when no subcommand matches the first argument.</summary>
    protected abstract bool ExecuteParent(ArraySegment<string> arguments, ICommandSender sender, out string response);

    public void RegisterCommand(ICommand command)
    {
        ArgumentNullException.ThrowIfNull(command);
        // A subcommand may be both listed in LoadGeneratedCommands and marked with the attribute.
        if (commands.Any(known => known.GetType() == command.GetType())) return;
        var names = (command.Aliases ?? []).Append(command.Command).Distinct(StringComparer.OrdinalIgnoreCase).ToArray();
        foreach (var name in names)
            if (string.IsNullOrEmpty(name) || name.Any(char.IsWhiteSpace) || byName.ContainsKey(name))
                throw new ArgumentException($"Subcommand '{name}' of '{Command}' is not one word or already exists");
        foreach (var name in names) byName.Add(name, command);
        commands.Add(command);
        (command as ParentCommand)?.Load();
    }

    internal void Load()
    {
        if (commands.Count == 0) LoadGeneratedCommands();
    }

    public bool Execute(ArraySegment<string> arguments, ICommandSender sender, out string response) =>
        arguments.Count > 0 && byName.TryGetValue(arguments[0], out var command)
            ? command.Execute(arguments[1..], sender, out response)
            : ExecuteParent(arguments, sender, out response);
}

/// <summary>The game's Remote Admin permissions.</summary>
[Flags]
public enum PlayerPermissions : ulong
{
    KickingAndShortTermBanning = 1,
    BanningUpToDay = 1 << 1,
    LongTermBanning = 1 << 2,
    ForceclassSelf = 1 << 3,
    ForceclassToSpectator = 1 << 4,
    ForceclassWithoutRestrictions = 1 << 5,
    GivingItems = 1 << 6,
    WarheadEvents = 1 << 7,
    RespawnEvents = 1 << 8,
    RoundEvents = 1 << 9,
    SetGroup = 1 << 10,
    GameplayData = 1 << 11,
    Overwatch = 1 << 12,
    FacilityManagement = 1 << 13,
    PlayersManagement = 1 << 14,
    PermissionsManagement = 1 << 15,
    ServerConsoleCommands = 1 << 16,
    ViewHiddenBadges = 1 << 17,
    ServerConfigs = 1 << 18,
    Broadcasting = 1 << 19,
    PlayerSensitiveDataAccess = 1 << 20,
    Noclip = 1 << 21,
    AFKImmunity = 1 << 22,
    AdminChat = 1 << 23,
    ViewHiddenGlobalBadges = 1 << 24,
    Announcer = 1 << 25,
    Effects = 1 << 26,
    FriendlyFireDetectorImmunity = 1 << 27,
    FriendlyFireDetectorTempDisable = 1 << 28,
    ServerLogLiveFeed = 1 << 29,
    ExecuteAs = 1 << 30,
    Vanish = 1UL << 31,
}

public static class CommandExtensions
{
    /// <summary>True when the sender has the permission. The server console has all of them.</summary>
    public static bool CheckPermission(this ICommandSender sender, PlayerPermissions permission) =>
        sender is PluginCommandContext context && (context.Permissions & (ulong)permission) != 0;

    /// <summary>Same, with a ready response when the permission is missing.</summary>
    public static bool CheckPermission(this ICommandSender sender, PlayerPermissions permission, out string response)
    {
        bool allowed = sender.CheckPermission(permission);
        response = allowed ? "" : $"You don't have permission to use this command! ({permission})";
        return allowed;
    }

    /// <summary>True when the sender has a plugin's permission, such as "myplugin.heal".
    /// See <see cref="PluginPermissions"/>.</summary>
    public static bool CheckPermission(this ICommandSender sender, string permission) =>
        sender is PluginCommandContext context && context.HasPermission(permission);

    /// <summary>Same, with a ready response when the permission is missing.</summary>
    public static bool CheckPermission(this ICommandSender sender, string permission, out string response)
    {
        bool allowed = sender.CheckPermission(permission);
        response = allowed ? "" : $"You don't have permission to use this command! ({permission})";
        return allowed;
    }

    /// <summary>The argument at this position.</summary>
    public static string At(this ArraySegment<string> arguments, int index) => arguments[index];
}

/// <summary>Turns the attributed classes of a plugin into registrations.</summary>
internal static class CommandLoader
{
    internal sealed record Loaded(ICommand Command, bool RemoteAdmin, bool Client, bool GameConsole)
    {
        internal bool Accepts(CommandSenderKind sender) => sender switch
        {
            CommandSenderKind.ClientConsole => Client,
            CommandSenderKind.ServerConsole => RemoteAdmin || GameConsole,
            _ => RemoteAdmin,
        };
    }

    internal static IEnumerable<Type> TypesOf(Assembly assembly)
    {
        try { return assembly.GetTypes(); }
        // An optional dependency that is not installed must not hide the other commands.
        catch (ReflectionTypeLoadException partial) { return partial.Types.OfType<Type>(); }
    }

    internal static List<Loaded> Load(IEnumerable<Type> types)
    {
        var found = types.Select(type => (Type: type, Handlers: type.GetCustomAttributes<CommandHandlerAttribute>(false)
            .Select(attribute => attribute.Type).ToArray())).Where(entry => entry.Handlers.Length != 0).ToArray();
        var instances = new Dictionary<Type, ICommand>();
        foreach (var (type, _) in found)
        {
            if (type.IsAbstract || !typeof(ICommand).IsAssignableFrom(type) || type.GetConstructor(Type.EmptyTypes) is null)
                throw new ArgumentException($"[CommandHandler] {type.Name} must be an ICommand class with a public constructor without parameters");
            instances.Add(type, (ICommand)Activator.CreateInstance(type)!);
        }
        foreach (var parent in instances.Values.OfType<ParentCommand>()) parent.Load();
        var loaded = new List<Loaded>();
        foreach (var (type, handlers) in found)
        {
            foreach (var handler in handlers.Where(handler => !IsRoot(handler)))
                if (instances.TryGetValue(handler, out var parent) && parent is ParentCommand group && handler != type)
                    group.RegisterCommand(instances[type]);
                else
                    throw new ArgumentException($"[CommandHandler] {type.Name}: {handler.Name} is not a command handler or a ParentCommand with its own [CommandHandler]");
            if (handlers.Any(IsRoot))
                loaded.Add(Place(instances[type], handlers));
        }
        return loaded;
    }

    internal static Loaded Place(ICommand command, Type[] handlers)
    {
        if (!handlers.Any(IsRoot)) throw new ArgumentException($"Command '{command.Command}' has no command handler");
        return new(command, handlers.Contains(typeof(RemoteAdminCommandHandler)),
            handlers.Contains(typeof(ClientCommandHandler)), handlers.Contains(typeof(GameConsoleCommandHandler)));
    }

    static bool IsRoot(Type type) => type == typeof(RemoteAdminCommandHandler) ||
        type == typeof(ClientCommandHandler) || type == typeof(GameConsoleCommandHandler);
}
