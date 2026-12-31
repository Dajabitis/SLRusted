using CommandSystem;
using LabApi.Features.Console;
using LabApi.Features.Wrappers;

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

    /// <summary>A player has what any provider gives. The first one is the server's own.</summary>
    public static class PermissionsManager
    {
        private static readonly Dictionary<Type, IPermissionsProvider> Providers = new()
        {
            [typeof(Permissions.Providers.DefaultPermissionsProvider)] = new Permissions.Providers.DefaultPermissionsProvider(),
        };

        /// <summary>Leaves only the server's own, when the plugins go.</summary>
        internal static void Forget()
        {
            foreach (Type added in Providers.Keys.Where(type => type != typeof(Permissions.Providers.DefaultPermissionsProvider)).ToArray())
                Providers.Remove(added);
        }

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
    /// <summary>The server's <c>perm</c>, so that plugins of both kinds get the same answer. LabAPI keeps a
    /// <c>permissions.yml</c> of its own instead. Plugins for LabAPI may only read it.</summary>
    public class DefaultPermissionsProvider : IPermissionsProvider
    {
        private static readonly HashSet<string> Warned = [];

        public string[] GetPermissions(Player player) => [.. player.GivenPermissions];
        public bool HasPermission(Player player, string specificPermission) => player.IsGiven(specificPermission);
        public bool HasPermissions(Player player, params string[] permissions) => permissions.All(permission => HasPermission(player, permission));
        public bool HasAnyPermission(Player player, params string[] permissions) => permissions.Any(permission => HasPermission(player, permission));
        public void AddPermissions(Player player, params string[] permissions) => Refuse("AddPermissions");
        public void RemovePermissions(Player player, params string[] permissions) => Refuse("RemovePermissions");

        private static void Refuse(string method)
        {
            string plugin = new System.Diagnostics.StackTrace().GetFrames()
                .Select(frame => frame.GetMethod()?.DeclaringType?.Assembly)
                .FirstOrDefault(assembly => assembly is not null && assembly != typeof(Player).Assembly)?.GetName().Name ?? "A plugin";
            lock (Warned)
                if (!Warned.Add($"{plugin} {method}")) return;
            Logger.Write("LabAPI", "WARN", $"{plugin} called {method}, which does nothing here: permissions are only changed with the perm command and by SLForge plugins");
        }
    }
}
