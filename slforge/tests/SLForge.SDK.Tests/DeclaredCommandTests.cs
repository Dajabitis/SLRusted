using SLForge.SDK.Features.Items;
using SLForge.SDK.Plugin;

internal static partial class Program
{
    sealed class DeclaredPlugin : CountingPlugin
    {
        internal TimeSpan Time;

        [Command("say", "Says it", Permission = nameof(AdminPermission.Broadcasting), Aliases = ["s"])]
        string Say(int times, string text) => $"{times}:{text}";

        [Command("mix", Everyone = true)]
        static string Mix(ItemTypeId item, bool on, float size = 1.5f, int? count = null) =>
            FormattableString.Invariant($"{item} {on} {size} {count?.ToString() ?? "none"}");

        [Command("wait", Everyone = true)]
        void Wait(TimeSpan time) => Time = time;

        [Command("me", Everyone = true)]
        string Me([Sender] SLForge.SDK.Features.Players.Player me) => me.Nickname;

        [Command("fun ping", "Pings", Everyone = true, Aliases = ["p"])]
        string Ping() => "pong";

        [Command("fun boom", Permission = nameof(AdminPermission.FacilityManagement))]
        string Boom(byte power) => $"boom {power}";

        [Command("broken", Everyone = true)]
        string Broken() => throw new InvalidOperationException("bug");
    }

    sealed class NoAccess { [Command("open")] string Open() => ""; }
    sealed class TwoAccess { [Command("open", Permission = "x", Everyone = true)] string Open() => ""; }
    sealed class BadType { [Command("fine", Everyone = true)] string Fine() => ""; [Command("bad", Everyone = true)] string Bad(object value) => ""; }
    sealed class AsyncVoid { [Command("later", Everyone = true)] async void Later() => await Task.Yield(); }
    sealed class Clash { [Command("a b", Everyone = true)] string B() => ""; [Command("a c", Everyone = true, Aliases = ["B"])] string C() => ""; }
    sealed class GroupAndCommand { [Command("a", Everyone = true)] string A() => ""; [Command("a b", Everyone = true)] string B() => ""; }

    static void DeclaredCommandTests()
    {
        var plugin = new DeclaredPlugin();
        var registered = plugin.Commands.RegisterFrom(plugin);
        (string? Text, bool Failed) Run(string line)
        {
            var words = line.Split(' ');
            var context = new PluginCommandContext(words[0], words[1..], CommandSenderKind.ServerConsole, null, 0);
            Check(plugin.TryDispatchCommand(context, out var reply), $"'{words[0]}' is registered");
            return (reply, context.Failed);
        }
        string? Permission(params string[] words)
        {
            Check(plugin.TryGetCommandClaim(words[0], words[1..], out _, out var permission), "claimed");
            return permission;
        }

        Check(Run("say 2 hello big world") == ("2:hello big world", false), "the last string takes the rest");
        Check(Run("S 2 x") == ("2:x", false) && Permission("s") == "Broadcasting", "aliases keep the permission");
        Check(Run("say 2") == ("Usage: say <times> <text...> - Says it", true), "a missing argument shows the usage");
        Check(Run("say two x") is { Failed: true, Text: var wrong } && wrong!.StartsWith("'two' is not a valid times"),
            "a wrong number is refused");
        Check(Run("mix medkit on") == ("Medkit True 1.5 none", false), "optional parameters use their defaults");
        Check(Run("mix Medkit off 0.25 7") == ("Medkit False 0.25 7", false), "numbers ignore the server's culture");
        Check(Run("mix medkit on 1 2 3").Failed && Run("mix 99999 on").Failed && Run("mix medkit maybe").Failed &&
            Run("mix medkit on NaN").Failed, "extra and invalid values are refused");
        Check(Run("wait 10m") == ("Done.", false) && plugin.Time == TimeSpan.FromMinutes(10), "time suffixes");
        Check(Run("wait 10").Failed && Run("wait -1h").Failed && Run("wait h").Failed, "invalid times are refused");
        Check(Run("me") == ("Only a player can use this command.", true), "the console is not a player");

        Check(Run("fun PING") == ("pong", false) && Run("fun p") == ("pong", false), "subcommand and its alias");
        Check(Run("fun boom 7") == ("boom 7", false) && Run("fun boom 256").Failed, "subcommand arguments are range checked");
        Check(Run("fun") is { Failed: true, Text: var usage } && usage!.Contains("fun ping - Pings") &&
            usage.Contains("fun boom <power>") && Run("fun other").Failed, "a group lists its subcommands");
        Check(Permission("fun", "boom") == "FacilityManagement" && Permission("fun", "BOOM") == "FacilityManagement" &&
            Permission("fun", "ping") is null && Permission("fun") is null, "each subcommand has its own permission");
        Check(Run("broken") == ("Command 'broken' failed.", true), "a crash is reported without its details");

        registered.Dispose();
        Check(plugin.CommandNames.Length == 0, "one token removes every declared command");
        foreach (var invalid in new object[] { new NoAccess(), new TwoAccess(), new BadType(), new AsyncVoid(), new Clash() })
            Expect<ArgumentException>(() => plugin.Commands.RegisterFrom(invalid));
        Expect<InvalidOperationException>(() => plugin.Commands.RegisterFrom(new GroupAndCommand()));
        Check(plugin.CommandNames.Length == 0, "an invalid declaration registers nothing");
    }
}
