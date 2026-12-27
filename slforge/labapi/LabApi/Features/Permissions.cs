extern alias sdk;
using CommandSystem;
using LabApi.Features.Console;
using LabApi.Features.Wrappers;
using LabApi.Loader.Features.Paths;
using LabApi.Loader.Features.Yaml;
using YamlDotNet.Core;
using SdkGroup = sdk::SLForge.SDK.Plugin.PermissionGroup;
using SdkPermissions = sdk::SLForge.SDK.Plugin.PluginPermissions;

namespace LabApi.Features.Permissions
{
    /// <summary>Decides which players have a plugin's permission.</summary>
    public interface IPermissionsProvider
    {
        string[] GetPermissions(Player player);
        bool HasPermissions(Player player, params string[] permissions);
        bool HasAnyPermission(Player player, params string[] permissions);
        bool HasPermission(Player player, string specificPermission) => HasAnyPermission(player, specificPermission);
        void AddPermissions(Player player, params string[] permissions);
        void RemovePermissions(Player player, params string[] permissions);
        void ReloadPermissions() { }
    }

    /// <summary>A player has what any provider gives. The first one is SLForge's own file.</summary>
    public static class PermissionsManager
    {
        private static readonly Dictionary<Type, IPermissionsProvider> Providers = new()
        {
            [typeof(Permissions.Providers.DefaultPermissionsProvider)] = new Permissions.Providers.DefaultPermissionsProvider(),
        };

        public static void RegisterProvider<T>() where T : IPermissionsProvider, new() => Providers.TryAdd(typeof(T), new T());
        public static void UnregisterProvider<T>() where T : IPermissionsProvider, new() => Providers.Remove(typeof(T));
        public static IPermissionsProvider? GetProvider<T>() where T : IPermissionsProvider, new() => Providers.GetValueOrDefault(typeof(T));

        public static Dictionary<Type, string[]> GetPermissionsByProvider(this Player player) =>
            Providers.ToDictionary(p => p.Key, p => p.Value.GetPermissions(player));
        public static string[] GetPermissions(this Player player) => [.. Providers.Values.SelectMany(p => p.GetPermissions(player))];
        public static bool HasPermissions(this Player player, params string[] permissions) => Providers.Values.Any(p => p.HasPermissions(player, permissions));
        public static bool HasAnyPermission(this Player player, params string[] permissions) => Providers.Values.Any(p => p.HasAnyPermission(player, permissions));
        public static bool HasPermission(this Player player, string specificPermission) => Providers.Values.Any(p => p.HasPermission(player, specificPermission));

        public static void AddPermissions(this Player player, params string[] permissions)
        {
            foreach (IPermissionsProvider provider in Providers.Values)
                provider.AddPermissions(player, permissions);
        }

        public static void RemovePermissions(this Player player, params string[] permissions)
        {
            foreach (IPermissionsProvider provider in Providers.Values)
                provider.RemovePermissions(player, permissions);
        }

        public static void ReloadAllPermissionsProviders()
        {
            foreach (IPermissionsProvider provider in Providers.Values)
                provider.ReloadPermissions();
        }
    }

    /// <summary>The server console has every permission.</summary>
    public static class PermissionsExtensions
    {
        public static Dictionary<Type, string[]> GetPermissionsByProvider(this ICommandSender sender) => Player.Get(sender)?.GetPermissionsByProvider() ?? [];
        public static string[] GetPermissions(this ICommandSender sender) => Player.Get(sender)?.GetPermissions() ?? [];
        public static bool HasPermissions(this ICommandSender sender, params string[] permissions) =>
            Player.Get(sender) is { } player ? player.HasPermissions(permissions) : sender is ServerConsoleSender;
        public static bool HasAnyPermission(this ICommandSender sender, params string[] permissions) =>
            Player.Get(sender) is { } player ? player.HasAnyPermission(permissions) : sender is ServerConsoleSender;
        public static bool HasPermission(this ICommandSender sender, string specificPermission) =>
            Player.Get(sender) is { } player ? player.HasPermission(specificPermission) : sender is ServerConsoleSender;
        public static void AddPermissions(this ICommandSender sender, params string[] permissions) => Player.Get(sender)?.AddPermissions(permissions);
        public static void RemovePermissions(this ICommandSender sender, params string[] permissions) => Player.Get(sender)?.RemovePermissions(permissions);
    }
}

namespace LabApi.Features.Permissions.Providers
{
    /// <summary>SLForge's <c>permissions.json</c>, so that plugins of both kinds share it. LabAPI keeps a
    /// <c>permissions.yml</c> of its own instead.</summary>
    public class DefaultPermissionsProvider : IPermissionsProvider
    {
        private const string LabApiFile = "permissions.yml";

        /// <summary>A group as LabAPI's file has it.</summary>
        private sealed class Group
        {
            public string[]? InheritedGroups { get; set; }
            public string[]? Permissions { get; set; }
        }

        public string[] GetPermissions(Player player) => [.. SdkPermissions.Of(player.PermissionsGroupName)];
        public bool HasPermission(Player player, string specificPermission) => SdkPermissions.Has(player.PermissionsGroupName, specificPermission);
        public bool HasPermissions(Player player, params string[] permissions) => permissions.All(permission => HasPermission(player, permission));
        public bool HasAnyPermission(Player player, params string[] permissions) => permissions.Any(permission => HasPermission(player, permission));
        public void AddPermissions(Player player, params string[] permissions) => SdkPermissions.Add(player.PermissionsGroupName, permissions);
        public void RemovePermissions(Player player, params string[] permissions) => SdkPermissions.Remove(player.PermissionsGroupName, permissions);
        void IPermissionsProvider.ReloadPermissions() => SdkPermissions.Reload();

        /// <summary>Takes over the groups of a server that has used LabAPI, as long as SLForge's file gives nobody anything.</summary>
        internal static void TakeOver()
        {
            string file = Path.Combine(PathManager.Configs.FullName, LabApiFile);
            if (!File.Exists(file) || SdkPermissions.Groups.Values.Any(group => group.Permissions.Count + group.InheritedGroups.Count > 0))
                return;
            try
            {
                Dictionary<string, SdkGroup> groups = (YamlConfigParser.Deserializer.Deserialize<Dictionary<string, Group?>?>(File.ReadAllText(file)) ?? [])
                    .ToDictionary(pair => pair.Key, pair => new SdkGroup
                    {
                        InheritedGroups = pair.Value?.InheritedGroups ?? [],
                        Permissions = pair.Value?.Permissions ?? [],
                    });
                if (groups.Values.Any(group => group.Permissions.Count > 0) && SdkPermissions.SetGroups(groups))
                    Logger.Write("LabAPI", "INFO", $"The permissions of {LabApiFile} are in SLForge's permissions.json now. Change them there, {LabApiFile} is not read any more");
            }
            catch (Exception e) when (e is YamlException or IOException or UnauthorizedAccessException)
            {
                Logger.Write("LabAPI", "ERROR", $"{file} could not be taken over: {e.Message}");
            }
        }
    }
}
