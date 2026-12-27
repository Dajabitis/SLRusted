using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

internal static unsafe partial class Program
{
    static void PermissionTests()
    {
        string directory = Directory.CreateTempSubdirectory("slforge-permissions").FullName;
        string file = Path.Combine(directory, "configs", "permissions.json");
        try
        {
            PluginPermissions.Use(file);
            Check(File.ReadAllText(file).Contains("\"inherited_groups\": []") && !PluginPermissions.Has(null, "a.b"), "a new file gives nothing");

            void Write(string text)
            {
                File.WriteAllText(file, text);
                PluginPermissions.Reload();
            }
            Write("""
                {
                  // Comments and a last comma are fine.
                  "default": { "permissions": ["shop.buy", null], },
                  "vip": { "inherited_groups": ["default", "loop"], "permissions": ["queue.*"] },
                  "loop": { "inherited_groups": ["vip"], "permissions": null },
                  "owner": { "permissions": [".*"] },
                  "admin": { "inherited_groups": ["limits"], "permissions": ["-admintools.rocket", ".*", "-secret.^*"] },
                  "deep": { "permissions": ["one.*", "two.*.*", "all.^*", "-all.not.*", "-all.*"] },
                  "root": { "permissions": [".^*"] },
                  "exact": { "permissions": ["tools.heal", "-tools.*", "same.a", "-same.a"] },
                  "mod": { "permissions": ["tools.*", "-tools.rocket", "-other.x"] },
                  "head": { "inherited_groups": ["mod"], "permissions": ["tools.rocket", "-tools.kick"] },
                  "chief": { "inherited_groups": ["head"] },
                  "both": { "inherited_groups": ["mod", "gives"] },
                  "gives": { "permissions": ["tools.rocket", "other.^*"] },
                  "limits": { "permissions": ["-shop.buy"] },
                  "empty": null,
                }
                """);
            Check(PluginPermissions.Has(null, "shop.buy") && !PluginPermissions.Has(null, "shop.sell"), "players without a group");
            Check(!PluginPermissions.Has("unknown", "shop.buy") && !PluginPermissions.Has("empty", "shop.buy"), "a group without permissions");
            Check(PluginPermissions.Has("vip", "queue.skip") && !PluginPermissions.Has("vip", "queue.skip.all")
                && !PluginPermissions.Has("vip", "queue") && !PluginPermissions.Has("vip", "queuer.skip"), "a star stands for one level");
            Check(PluginPermissions.Has("deep", "two.a") && PluginPermissions.Has("deep", "two.a.b")
                && !PluginPermissions.Has("deep", "two.a.b.c") && !PluginPermissions.Has("deep", "two"), "two stars stand for up to two levels");
            Check(PluginPermissions.Has("deep", "all.a.b") && PluginPermissions.Has("deep", "all.a.b.c.d")
                && !PluginPermissions.Has("deep", "all.a") && !PluginPermissions.Has("deep", "all.not.a")
                && PluginPermissions.Has("deep", "all.not.a.b") && PluginPermissions.Has("root", "a.b.c"), "every level, less what is refused");
            Check(PluginPermissions.Of("deep").SequenceEqual(["one.*", "two.*.*", "all.^*"]), "a smaller refusal does not hide what is given");
            Check(PluginPermissions.Has("vip", "shop.buy") && PluginPermissions.Has("loop", "queue.skip"), "inherited, also in a circle");
            Check(PluginPermissions.Has("owner", "admintools.rocket") && PluginPermissions.Has("owner", "word"), "everything");
            Check(PluginPermissions.Has("admin", "admintools.heal") && !PluginPermissions.Has("admin", "admintools.rocket")
                && !PluginPermissions.Has("admin", "secret.door") && !PluginPermissions.Has("admin", "secret.door.open")
                && PluginPermissions.Has("admin", "shop.buy"), "a group's own entry wins over an inherited one");
            Check(PluginPermissions.Has("exact", "tools.heal") && !PluginPermissions.Has("exact", "tools.kick")
                && !PluginPermissions.Has("exact", "same.a"), "the more exact entry wins, and a refusal over its equal");
            Check(!PluginPermissions.Has("mod", "tools.rocket") && PluginPermissions.Has("head", "tools.rocket")
                && PluginPermissions.Has("mod", "tools.kick") && !PluginPermissions.Has("head", "tools.kick")
                && PluginPermissions.Has("head", "tools.heal"), "a group changes what it inherits");
            Check(PluginPermissions.Has("chief", "tools.rocket") && !PluginPermissions.Has("chief", "tools.kick"), "the nearer group wins");
            Check(!PluginPermissions.Has("both", "tools.rocket") && !PluginPermissions.Has("both", "other.x")
                && PluginPermissions.Has("both", "other.y"), "groups inherited side by side count as one");
            Check(PluginPermissions.Of("head").SequenceEqual(["tools.rocket", "tools.*"]) && PluginPermissions.Of("exact").SequenceEqual(["tools.heal"]), "list of what counts");
            Check(!PluginPermissions.Has("limits", "admintools.heal"), "a refusal gives nothing");
            Check(PluginPermissions.Of("vip").SequenceEqual(["queue.*", "shop.buy"]) && PluginPermissions.Of("admin").SequenceEqual([".*"]), "list");

            Check(PluginPermissions.Add("vip", "shop.sell", "shop.sell") && PluginPermissions.Remove("vip", "queue.*"), "changed");
            Check(PluginPermissions.Add("admin", "admintools.rocket"), "no longer refused");
            PluginPermissions.Reload();
            Check(PluginPermissions.Has("vip", "shop.sell") && !PluginPermissions.Has("vip", "queue.skip")
                && PluginPermissions.Has("admin", "admintools.rocket") && !PluginPermissions.Has("admin", "secret.door"), "changes are in the file");

            Write("{ \"vip\": ");
            string broken = File.ReadAllText(file);
            Check(PluginPermissions.Has("vip", "shop.sell"), "a broken file changes nothing");
            Check(!PluginPermissions.Add("vip", "x.y") && File.ReadAllText(file) == broken, "a broken file is not written over");
            Write("""{ "vip": { "permissions": ["fixture.CustomPermission"] } }""");

            var player = Player.GetByConnectionId(ConnectionId);
            Check(player.GroupName == "vip" && player.HasPermission("fixture.CustomPermission") && !player.HasPermission("x.y"), "a player's group");
            var console = new PluginCommandContext("c", [], CommandSenderKind.ServerConsole, null, 0, ulong.MaxValue);
            var query = new PluginCommandContext("c", [], CommandSenderKind.Query, null, 0, 1);
            Check(CommandSystem.CommandExtensions.CheckPermission(console, "x.y") && !query.HasPermission("x.y"), "console and a limited query client");
            Check(!CommandSystem.CommandExtensions.CheckPermission(query, "x.y", out string reply) && reply.Contains("x.y"), "the reply names it");
        }
        finally { Directory.Delete(directory, recursive: true); }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GPlayerGroup(IntPtr c, SLForge.SDK.EntityHandle h, byte* bytes, int capacity, int* count)
    {
        *count = Encoding.UTF8.GetBytes("vip", new Span<byte>(bytes, capacity));
        return 0;
    }
}
