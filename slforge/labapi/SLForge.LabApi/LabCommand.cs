extern alias sdk;
using System.Reflection;
using CommandSystem;
using LabApi.Features.Enums;
using LabApi.Features.Wrappers;
using RemoteAdmin;
using SdkCommands = sdk::CommandSystem;
using SdkPlugin = sdk::SLForge.SDK.Plugin;

namespace SLForge.LabApi;

/// <summary>A LabAPI plugin's command as one of SLForge's.</summary>
internal sealed class LabCommand(ICommand command) : SdkCommands.ICommand, SdkCommands.IUsageProvider
{
    private static readonly Dictionary<Type, Type> Places = new()
    {
        [typeof(RemoteAdminCommandHandler)] = typeof(SdkCommands.RemoteAdminCommandHandler),
        [typeof(ClientCommandHandler)] = typeof(SdkCommands.ClientCommandHandler),
        [typeof(GameConsoleCommandHandler)] = typeof(SdkCommands.GameConsoleCommandHandler),
    };

    private readonly string _method = $"{UnityEngine.PluginMeter.Describe(command.GetType())}.Execute()";

    public string Command => command.Command;
    public string[] Aliases => command.Aliases ?? [];
    public string Description => command.Description ?? string.Empty;
    public string[] Usage => (command as IUsageProvider)?.Usage ?? [];

    public bool Execute(ArraySegment<string> arguments, SdkCommands.ICommandSender sender, out string response)
    {
        ICommandSender from = sender is SdkPlugin.PluginCommandContext context && context.TryGetPlayer(out var player)
            ? new PlayerCommandSender(Player.Of(player).ReferenceHub, context.Permissions)
            : new ServerConsoleSender();
        // Someone whose player is gone must not count as the console, which may do everything.
        if (from is ServerConsoleSender && sender is not SdkPlugin.PluginCommandContext { ConnectionId: null })
        {
            response = "You are no longer on the server.";
            return false;
        }
        bool done;
        using (UnityEngine.PluginMeter.Measure(UnityEngine.PluginMeter.NameOf(command.GetType()), _method))
            done = command.Execute(arguments, from, out response);
        response ??= string.Empty;
        return done;
    }

    /// <summary>Keeps a command in <see cref="All"/> until its plugin is unloaded.</summary>
    private sealed class Known(ICommand command, Type[] places) : IDisposable
    {
        public ICommand Command { get; } = command;
        public bool IsFor(Type place) => places.Contains(place);
        public void Dispose() => All.Remove(this);
    }

    private static readonly List<Known> All = [];

    /// <summary>The plugins' command of that name or alias.</summary>
    public static ICommand? Find(string name, CommandType type)
    {
        Type place = type switch
        {
            CommandType.Console => typeof(SdkCommands.GameConsoleCommandHandler),
            CommandType.RemoteAdmin => typeof(SdkCommands.RemoteAdminCommandHandler),
            _ => typeof(SdkCommands.ClientCommandHandler),
        };
        return All.Find(known => known.IsFor(place) && (known.Command.Aliases ?? []).Append(known.Command.Command)
            .Contains(name, StringComparer.OrdinalIgnoreCase))?.Command;
    }

    /// <summary>Registers the <c>[CommandHandler]</c> classes among the types.</summary>
    public static List<IDisposable> Register(SdkPlugin.IPluginCommands commands, IEnumerable<Type> types, Action<string> problem)
    {
        var found = new Dictionary<Type, (ICommand Command, Type[] Handlers)>();
        foreach (Type type in types)
        {
            Type[] handlers = [.. type.GetCustomAttributesData()
                .Where(attribute => attribute.AttributeType == typeof(CommandHandlerAttribute))
                .Select(attribute => (Type)attribute.ConstructorArguments[0].Value!)];
            if (handlers.Length == 0 || type.IsAbstract || !typeof(ICommand).IsAssignableFrom(type))
                continue;
            try { found.Add(type, ((ICommand)Activator.CreateInstance(type, nonPublic: true)!, handlers)); }
            catch (Exception e) { problem($"Command {type.Name} could not be created: {PluginLoader.Explain(e)}"); }
        }

        List<IDisposable> registered = [];
        foreach (var (type, (command, handlers)) in found)
        {
            try
            {
                foreach (Type handler in handlers.Where(handler => !Places.ContainsKey(handler)))
                {
                    if (!found.TryGetValue(handler, out var parent) || parent.Command is not ParentCommand group || handler == type)
                        throw new InvalidOperationException($"{handler.Name} is not a known command handler");
                    group.RegisterCommand(command);
                }
                Type[] places = [.. handlers.Where(Places.ContainsKey).Select(handler => Places[handler])];
                if (places.Length == 0)
                    continue;
                registered.Add(commands.Register(new LabCommand(command), places));
                Known known = new(command, places);
                All.Add(known);
                registered.Add(known);
            }
            catch (Exception e) { problem($"Command {type.Name} could not be registered: {PluginLoader.Explain(e)}"); }
        }
        return registered;
    }
}
