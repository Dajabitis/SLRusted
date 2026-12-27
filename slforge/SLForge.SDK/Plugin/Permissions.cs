using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text.Json;
using System.Text.Json.Serialization;
using SLForge.SDK.Features.Players;

namespace SLForge.SDK.Plugin;

/// <summary>
/// The ranks and permissions of the server's <c>perm</c> command. Changes count at once, are saved, reach the servers
/// of all ports, and stand in <c>perm log</c> with the plugin's name. Permissions are such as "myplugin.heal", without
/// regard to capital letters. "myplugin.*" stands for the level below "myplugin", "myplugin.*.*" for up to two levels,
/// "myplugin.^*" for all levels, and ".*" for everything but the Remote Admin, whose permissions begin with "ra.".
/// </summary>
public static class Permissions
{
    /// <summary>The rank of players who have no other one.</summary>
    public const string DefaultGroup = "default";

    /// <summary>Somebody by user id, such as "76561198000000000@steam", who need not be on the server.</summary>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static PermissionUser User(string userId) => new(userId, NameOf(Assembly.GetCallingAssembly()));

    /// <summary>What is kept of a player. A rank they only have until they leave counts in
    /// <see cref="Player.HasPermission"/>, not here.</summary>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static PermissionUser User(Player player) => new(player.UserId ?? "", NameOf(Assembly.GetCallingAssembly()));

    /// <summary>A rank by its name, whether there is one or not.</summary>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static PermissionGroup Group(string name) => new(name, NameOf(Assembly.GetCallingAssembly()));

    /// <summary>All ranks, the one with the most weight first.</summary>
    public static IReadOnlyList<PermissionGroupInfo> Groups => PermissionRequest.Ask<PermissionGroupInfo[]>(new { op = "ranks" }) ?? [];

    /// <summary>Everybody who has a rank or permissions of their own.</summary>
    public static IReadOnlyList<PermissionUserInfo> Users => PermissionRequest.Ask<PermissionUserInfo[]>(new { op = "users" }) ?? [];

    /// <summary>Tells the server about a permission of the plugin, so that <c>perm permissions</c> lists it.</summary>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static bool Declare(string permission, string description)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(permission);
        ArgumentNullException.ThrowIfNull(description);
        return PermissionRequest.Ask<bool>(new { op = "declare", plugin = NameOf(Assembly.GetCallingAssembly()), permission, about = description });
    }

    private static string NameOf(Assembly plugin) => plugin.GetName().Name ?? "?";
}

/// <summary>A rank as it was when it was read.</summary>
public sealed record PermissionGroupInfo
{
    public string Name { get; init; } = "";
    /// <summary>The badge in the game, empty for none.</summary>
    public string Title { get; init; } = "";
    /// <summary>Empty for the default one.</summary>
    public string Color { get; init; } = "";
    /// <summary>Decides which rank is shown, which one wins, and who may change or kick whom.</summary>
    public byte Weight { get; init; }
    [JsonPropertyName("hidden")] public bool IsHidden { get; init; }
    /// <summary>Ranks whose permissions this one has too.</summary>
    [JsonPropertyName("inherits")] public IReadOnlyList<string> InheritedGroups { get; init; } = [];
    /// <summary>The rank's own entries: true gives, false refuses.</summary>
    public IReadOnlyDictionary<string, bool> Permissions { get; init; } = new Dictionary<string, bool>();
}

/// <summary>A user as they were when they were read.</summary>
public sealed record PermissionUserInfo
{
    public string Id { get; init; } = "";
    /// <summary>When they were last changed, only to be shown. Empty when it is not known.</summary>
    public string Nickname { get; init; } = "";
    /// <summary>The one with the most weight first, "default" without any other.</summary>
    [JsonPropertyName("ranks")] public IReadOnlyList<string> Groups { get; init; } = [];
    /// <summary>The user's own entries: true gives, false refuses.</summary>
    public IReadOnlyDictionary<string, bool> Permissions { get; init; } = new Dictionary<string, bool>();
}

/// <summary>Asks and changes what a user has. What changes something returns false when it could not be done, and the
/// console says why.</summary>
public readonly struct PermissionUser
{
    private readonly string plugin;

    internal PermissionUser(string id, string plugin) => (Id, this.plugin) = (id, plugin);

    public string Id { get; }
    public PermissionUserInfo? Info => PermissionRequest.Ask<PermissionUserInfo>(new { op = "user", id = Id });
    public bool Has(string permission) => SlForgeGame.PermissionCheck(PermissionRequest.OfUser, default, $"{Id}\n{permission}");
    /// <summary>The answer with its reason, such as "yes, shop.* = true (rank vip)".</summary>
    public string? Explain(string permission) => PermissionRequest.Ask<string>(new { op = "explain", user = Id, permission });

    /// <summary>Gives a permission, or refuses it with false.</summary>
    public bool Set(string permission, bool value) => Change("set", permission, value);
    /// <summary>Removes the user's own entry; their ranks may still give it.</summary>
    public bool Unset(string permission) => Change("unset", permission);
    public bool AddGroup(string group) => Change("add_rank", group);
    public bool RemoveGroup(string group) => Change("remove_rank", group);
    /// <summary>Makes this their only rank.</summary>
    public bool SetGroup(string group) => Change("set_rank", group);
    /// <summary>Removes all ranks and permissions.</summary>
    public bool Clear() => Change("clear");

    private bool Change(string what, string value = "", bool on = false) => PermissionRequest.Change(new { op = "change", plugin, what, user = Id, value, on });
}

/// <summary>Asks and changes a rank. What changes something returns false when it could not be done, and the console
/// says why.</summary>
public readonly struct PermissionGroup
{
    private readonly string plugin;

    internal PermissionGroup(string name, string plugin) => (Name, this.plugin) = (name, plugin);

    public string Name { get; }
    /// <summary>Null when there is no such rank.</summary>
    public PermissionGroupInfo? Info
    {
        get
        {
            string name = Name;
            return Permissions.Groups.FirstOrDefault(group => group.Name.Equals(name, StringComparison.OrdinalIgnoreCase));
        }
    }
    public IReadOnlyList<PermissionUserInfo> Members
    {
        get
        {
            string name = Name;
            return [.. Permissions.Users.Where(user => user.Groups.Contains(name, StringComparer.OrdinalIgnoreCase))];
        }
    }
    public bool Has(string permission) => SlForgeGame.PermissionCheck(PermissionRequest.OfGroup, default, $"{Name}\n{permission}");
    /// <summary>The answer with its reason, such as "yes, shop.* = true (rank vip)".</summary>
    public string? Explain(string permission) => PermissionRequest.Ask<string>(new { op = "explain", rank = Name, permission });

    public bool Create() => Change("create");
    /// <summary>Takes it from everybody who has it, too.</summary>
    public bool Delete() => Change("delete");
    /// <summary>Gives a permission, or refuses it with false.</summary>
    public bool Set(string permission, bool value) => Change("set", permission, value);
    /// <summary>Removes the rank's own entry; what it inherits may still give it.</summary>
    public bool Unset(string permission) => Change("unset", permission);
    public bool AddInherited(string group) => Change("add_rank", group);
    public bool RemoveInherited(string group) => Change("remove_rank", group);
    /// <summary>Removes the rank's own permissions.</summary>
    public bool Clear() => Change("clear");
    /// <summary>The badge in the game, empty for none.</summary>
    public bool SetTitle(string title) => Change("name", title);
    /// <summary>One of the game's colors, such as "red".</summary>
    public bool SetColor(string color) => Change("color", color);
    public bool SetWeight(byte weight) => Change("weight", number: weight);
    /// <summary>A hidden badge is not shown until the player asks for it.</summary>
    public bool SetHidden(bool hidden) => Change("hidden", on: hidden);

    private bool Change(string what, string value = "", bool on = false, byte number = 0) =>
        PermissionRequest.Change(new { op = "change", plugin, what, rank = Name, value, on, number });
}

/// <summary>Talks to the server, which keeps the permissions.</summary>
internal static class PermissionRequest
{
    internal const int OfPlayer = 0, OfUser = 1, OfGroup = 2;

    private static readonly JsonSerializerOptions Format = new() { PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower };

    internal static T? Ask<T>(object request, EntityHandle player = default)
    {
        string? reply = SlForgeGame.PermissionRequest(player, JsonSerializer.Serialize(request, Format));
        if (reply is null) return default;
        if (reply.StartsWith('+')) return JsonSerializer.Deserialize<T>(reply.AsSpan(1), Format);
        Log.Warn($"Permissions: {reply.AsSpan(1)}");
        return default;
    }

    /// <summary>True also when it was like that already.</summary>
    internal static bool Change(object request) => Ask<bool?>(request) is not null;
}
