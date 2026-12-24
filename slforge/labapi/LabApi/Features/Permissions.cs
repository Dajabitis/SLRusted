using CommandSystem;
using LabApi.Features.Wrappers;

namespace LabApi.Features.Permissions;

/// <summary>Decides which players have a plugin's permission.</summary>
public interface IPermissionsProvider
{
    string[] GetPermissions(Player player);
    bool HasPermissions(Player player, params string[] permissions);
    bool HasAnyPermission(Player player, params string[] permissions);
}

/// <summary>Without a provider from a plugin, no player has any permission. The server console has all of them.</summary>
public static class PermissionsManager
{
    private static readonly Dictionary<Type, IPermissionsProvider> Providers = [];

    public static void RegisterProvider<T>() where T : IPermissionsProvider, new() => Providers.TryAdd(typeof(T), new T());
    public static void UnregisterProvider<T>() where T : IPermissionsProvider, new() => Providers.Remove(typeof(T));

    public static string[] GetPermissions(this Player player) => [.. Providers.Values.SelectMany(p => p.GetPermissions(player))];
    public static bool HasPermissions(this Player player, params string[] permissions) => Providers.Values.Any(p => p.HasPermissions(player, permissions));
    public static bool HasAnyPermission(this Player player, params string[] permissions) => Providers.Values.Any(p => p.HasAnyPermission(player, permissions));
}

public static class PermissionsExtensions
{
    public static bool HasPermissions(this ICommandSender sender, params string[] permissions) =>
        Player.Get(sender) is { } player ? player.HasPermissions(permissions) : sender is ServerConsoleSender;
    public static bool HasAnyPermission(this ICommandSender sender, params string[] permissions) =>
        Player.Get(sender) is { } player ? player.HasAnyPermission(permissions) : sender is ServerConsoleSender;
}
