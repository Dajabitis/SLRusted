using CommandSystem;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

internal static partial class Program
{
    public abstract class Reply(string name, params string[] aliases) : ICommand
    {
        public string Command => name;
        public string[] Aliases => aliases;
        public string Description => "";
        public virtual bool Execute(ArraySegment<string> arguments, ICommandSender sender, out string response)
        {
            response = $"{name}({string.Join(',', arguments.ToArray())})";
            return true;
        }
    }

    [CommandHandler(typeof(RemoteAdminCommandHandler))]
    public class AdminOnly() : Reply("admin", "a")
    {
        public override bool Execute(ArraySegment<string> arguments, ICommandSender sender, out string response) =>
            sender.CheckPermission(PlayerPermissions.GivingItems, out response) && base.Execute(arguments, sender, out response);
    }

    [CommandHandler(typeof(ClientCommandHandler))]
    public class ClientOnly() : Reply("client")
    {
        public override bool Execute(ArraySegment<string> arguments, ICommandSender sender, out string response)
        {
            response = $"{sender.LogName} {Player.Get(sender) is null}";
            return false;
        }
    }

    [CommandHandler(typeof(GameConsoleCommandHandler))]
    public class ConsoleOnly() : Reply("console");

    [CommandHandler(typeof(RemoteAdminCommandHandler)), CommandHandler(typeof(ClientCommandHandler))]
    public class Fun : ParentCommand
    {
        public override string Command => "fun";
        public override string[] Aliases => [];
        public override string Description => "";
        public override void LoadGeneratedCommands() => RegisterCommand(new Boom());
        protected override bool ExecuteParent(ArraySegment<string> arguments, ICommandSender sender, out string response)
        {
            response = "subcommands: " + string.Join(' ', AllCommands.Select(command => command.Command));
            return false;
        }
    }

    // Listed by the parent and attributed, as in the LabAPI example.
    [CommandHandler(typeof(Fun))]
    public class Boom() : Reply("boom", "b");
    [CommandHandler(typeof(Fun))]
    public class Ping() : Reply("ping");

    [CommandHandler(typeof(RemoteAdminCommandHandler))]
    public class NotACommand;
    [CommandHandler(typeof(string))]
    public class WrongHandler() : Reply("wrong");
    [CommandHandler(typeof(Fun))]
    public class SameAlias() : Reply("other", "B");

    static void CommandSystemTests()
    {
        Check(AdminPermission.All.Select((p, i) => (p.Name, Value: 1UL << i)).All(p =>
            Enum.Parse<PlayerPermissions>(p.Name!) == (PlayerPermissions)p.Value), "permission values follow the game's order");

        PluginCommandRegistry Registry(params Type[] types)
        {
            var registry = new PluginCommandRegistry(_ => false);
            registry.RegisterHandlers(types);
            return registry;
        }
        var commands = Registry(typeof(AdminOnly), typeof(ClientOnly), typeof(ConsoleOnly), typeof(Ping), typeof(Fun), typeof(Boom), typeof(string));
        (string? Text, bool Failed) Run(string line, ulong permissions = 0)
        {
            var words = line.Split(' ');
            var context = new PluginCommandContext(words[0], words[1..], CommandSenderKind.ServerConsole, null, 0, permissions);
            Check(commands.TryDispatch(context, null, out var reply), $"'{words[0]}' is registered");
            return (reply, context.Failed);
        }
        bool Offered(string name, CommandSenderKind sender) => commands.TryGetClaim(name, sender, out _, out _);

        Check(Run("admin x") == ("You don't have permission to use this command! (GivingItems)", true) &&
            Run("A x y", (ulong)PlayerPermissions.GivingItems) == ("admin(x,y)", false), "permission check and alias");
        Check(Run("client") == ("Server True", true), "the console is not a player");
        Check(Run("fun") == ("subcommands: boom ping", true) && Run("fun nope").Failed, "parent without a subcommand");
        Check(Run("fun B 1 2") == ("boom(1,2)", false) && Run("fun ping") == ("ping()", false), "subcommands get their own arguments");

        Check(Offered("admin", CommandSenderKind.RemoteAdmin) && Offered("admin", CommandSenderKind.ServerConsole) &&
            Offered("admin", CommandSenderKind.Query) && !Offered("admin", CommandSenderKind.ClientConsole),
            "Remote Admin commands are hidden from the client console");
        Check(Offered("client", CommandSenderKind.ClientConsole) && !Offered("client", CommandSenderKind.RemoteAdmin) &&
            !Offered("client", CommandSenderKind.ServerConsole), "client commands");
        Check(Offered("console", CommandSenderKind.ServerConsole) && !Offered("console", CommandSenderKind.RemoteAdmin),
            "server console commands");
        Check(Offered("fun", CommandSenderKind.ClientConsole) && Offered("fun", CommandSenderKind.RemoteAdmin), "several handlers");
        Check(!Offered("boom", CommandSenderKind.RemoteAdmin), "a subcommand is not a command");

        Expect<ArgumentException>(() => Registry(typeof(NotACommand)));
        Expect<ArgumentException>(() => Registry(typeof(WrongHandler)));
        Expect<ArgumentException>(() => Registry(typeof(Ping)));
        Expect<ArgumentException>(() => Registry(typeof(Fun), typeof(SameAlias)));
    }
}
