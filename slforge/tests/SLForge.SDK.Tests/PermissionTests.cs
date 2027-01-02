using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

/// <summary>What the server decides is tested in Rust; here is what plugins send and get.</summary>
internal static unsafe partial class Program
{
    static readonly List<string> AskedPermissions = [];
    static string permissionReply = "+true";

    static void PermissionTests()
    {
        const string id = "76561198000000001@steam";
        var player = Player.GetByConnectionId(ConnectionId);
        Check(player.GroupName == "vip" && player.HasPermission(" fixture.Yes ") && !player.HasPermission("fixture.no"), "a player");
        Check(AskedPermissions.SequenceEqual(["0 fixture.Yes", "0 fixture.no"]), "asked by the handle");
        AskedPermissions.Clear();
        Check(Permissions.User(id).Has("fixture.yes") && !Permissions.Group("vip").Has("fixture.no"), "a user and a rank");
        Check(AskedPermissions.SequenceEqual([$"1 {id}\nfixture.yes", "2 vip\nfixture.no"]), "asked by name");

        AskedPermissions.Clear();
        string plugin = typeof(Program).Assembly.GetName().Name!;
        Check(Permissions.User(id).Set("shop.buy", true) && Permissions.Group("vip").SetWeight(9), "changed");
        Check(AskedPermissions[0] == $"{{\"op\":\"change\",\"plugin\":\"{plugin}\",\"what\":\"set\",\"user\":\"{id}\",\"value\":\"shop.buy\",\"on\":true}}", AskedPermissions[0]);
        Check(AskedPermissions[1].Contains("\"what\":\"weight\",\"rank\":\"vip\"") && AskedPermissions[1].Contains("\"number\":9"), AskedPermissions[1]);
        permissionReply = "+false";
        Check(Permissions.Group("vip").Create(), "it was like that already");
        permissionReply = "-There is no rank vip.";
        Check(!Permissions.Group("vip").Delete() && Permissions.User(id).Info is null && Permissions.Groups.Count == 0, "refused");

        permissionReply = """+[{"name":"vip","title":"VIP","color":"red","weight":9,"hidden":true,"inherits":["default"],"permissions":{"shop.buy":true,"shop.sell":false}}]""";
        PermissionGroupInfo vip = Permissions.Group("VIP").Info!;
        Check(vip is { Name: "vip", Title: "VIP", Color: "red", Weight: 9, IsHidden: true } && vip.InheritedGroups.Single() == "default"
            && vip.Permissions["shop.buy"] && !vip.Permissions["shop.sell"], "a rank");
        permissionReply = $$$"""+{"id":"{{{id}}}","nickname":"Nick","ranks":["vip"],"permissions":{}}""";
        Check(Permissions.User(id).Info is { Nickname: "Nick" } user && user.Groups.Single() == "vip", "a user");
        permissionReply = "+[" + string.Join(',', Enumerable.Repeat("\"some.permission\"", 1000)) + "]";
        Check(player.GetPermissions().Count == 1000, "a reply longer than the first buffer");

        List<PermissionsChangedEvent> heard = [];
        PluginEventSubscriptions events = new(action => action());
        permissionReply = """+[{"revision":4,"user":null,"rank":"old","text":"before"}]""";
        Check(!PermissionHub.NeedsTurn, "nobody listens");
        IDisposable listening = events.Server.PermissionsChanged(heard.Add);
        PermissionHub.Turn();
        Check(heard.Count == 0, "what was before is no news");
        AskedPermissions.Clear();
        permissionReply = $$"""+[{"revision":5,"user":"{{id}}","rank":null,"text":"gave rank vip"},{"revision":6,"user":null,"rank":null,"text":""}]""";
        PermissionHub.Turn();
        Check(AskedPermissions.Single().Contains("\"after\":4") && heard.Count == 2 && heard[0].UserId == id && heard[0].Group is null
            && heard[1].UserId is null && heard[1].Text.Length == 0, "told in order");
        listening.Dispose();
        Check(!PermissionHub.NeedsTurn, "no longer");

        permissionReply = "+true";
        var console = new PluginCommandContext("c", [], CommandSenderKind.ServerConsole, null, 0, ulong.MaxValue);
        var query = new PluginCommandContext("c", [], CommandSenderKind.Query, null, 0, 1);
        Check(CommandSystem.CommandExtensions.CheckPermission(console, "x.y") && !query.HasPermission("x.y"), "console and a limited query client");
        Check(!CommandSystem.CommandExtensions.CheckPermission(query, "x.y", out string reply) && reply.Contains("x.y"), "the reply names it");
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GPlayerGroup(IntPtr c, SLForge.SDK.EntityHandle h, byte* bytes, int capacity, int* count)
    {
        *count = Encoding.UTF8.GetBytes("vip", new Span<byte>(bytes, capacity));
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GPermissionCheck(IntPtr c, int who, SLForge.SDK.EntityHandle h, byte* bytes, int length, int* given)
    {
        string asked = Encoding.UTF8.GetString(bytes, length);
        AskedPermissions.Add($"{who} {asked}");
        *given = asked.EndsWith("yes", StringComparison.OrdinalIgnoreCase) || asked == "fixture.CustomPermission" ? 1 : 0;
        return 0;
    }

    static void WorldRequestTests()
    {
        var player = Player.GetByConnectionId(ConnectionId);
        Check(WorldRequests.TryAsk("""{"op":"teslas"}""", out string? answer) && answer == """["0",{"op":"teslas"}]""", "about the world");
        Check(WorldRequests.TryAsk("""{"op":"player"}""", out answer, player) && answer.StartsWith($"[\"{player.Handle.Id}\"", StringComparison.Ordinal), "about a player");
        string text = $$"""{"op":"intercom","text":"{{new string('x', 5000)}}"}""";
        Check(WorldRequests.TryAsk(text, out answer) && answer.Contains(text, StringComparison.Ordinal), "longer than the first buffer");
        Check(!WorldRequests.TryAsk("""{"op":"lockers"}""", out answer) && answer is null, "refused");
        Expect<ArgumentException>(() => WorldRequests.TryAsk(" ", out _));
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GWorldRequest(IntPtr c, SLForge.SDK.EntityHandle h, byte* bytes, int length, byte* reply, int capacity, int* count)
    {
        string asked = Encoding.UTF8.GetString(bytes, length);
        byte[] answer = Encoding.UTF8.GetBytes(asked.Contains("\"lockers\"") ? "-no lockers" : $"+[\"{h.Id}\",{asked}]");
        *count = answer.Length;
        if (answer.Length > capacity) return 4;
        answer.CopyTo(new Span<byte>(reply, capacity));
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GPermissionRequest(IntPtr c, SLForge.SDK.EntityHandle h, byte* bytes, int length, byte* reply, int capacity, int* count)
    {
        AskedPermissions.Add(Encoding.UTF8.GetString(bytes, length));
        byte[] text = Encoding.UTF8.GetBytes(permissionReply);
        *count = text.Length;
        if (text.Length > capacity) return 4;
        text.CopyTo(new Span<byte>(reply, capacity));
        return 0;
    }
}
