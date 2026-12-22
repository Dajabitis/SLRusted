using System.Reflection;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Plugin;

internal static unsafe partial class Program
{
    private static void TypedOnlyEventContractTests()
    {
        // Lifecycle hooks remain virtual; every typed event hook was removed from Plugin.
        MethodInfo[] declared = typeof(Plugin).GetMethods(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly);
        Check(declared.Where(static m => m.Name.StartsWith("On", StringComparison.Ordinal))
                .Select(static m => m.Name).Order(StringComparer.Ordinal)
                .SequenceEqual(new[] { "OnDisabled", "OnEnabled" }),
            "Plugin exposes only lifecycle OnEnabled/OnDisabled hooks");
        Check(typeof(Plugin).GetProperties(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic)
                .All(static p => !p.Name.StartsWith("Legacy", StringComparison.Ordinal)),
            "Plugin exposes no legacy event binding properties");
        Check(typeof(Plugin).Assembly.GetType("SLForge.SDK.Events.PluginNotifications") is null,
            "declarative notification catalog removed");

        Check(typeof(IPluginEvents).GetMethods().All(static m => m.IsSpecialName && m.Name.StartsWith("get_", StringComparison.Ordinal)),
            "root event surface exposes domain getters only");
        Check(typeof(InventorySubscriptions).GetMethod("ItemUseStarted") is not null &&
            typeof(FirearmSubscriptions).GetMethod("ReloadStarted") is not null,
            "phase subscriptions belong to their domains");

        // No implicit callback without a typed subscription; one typed subscription delivers exactly once.
        var plugin = new CountingPlugin();
        var delivered = new List<string>();
        var change = new RoleChangedEvent(ConnectionId, NetId, PlayerId, RoleTypeId.ClassD,
            RoleTypeId.Scientist, RoleSpawnFlags.None, 7);
        plugin.EventChannels.RoleChangedChannel.Publish(change);
        Check(delivered.Count == 0, "unsubscribed plugin receives no implicit callback");
        using var token = plugin.Events.Player.RoleChanged(_ => delivered.Add("typed"), priority: 3);
        plugin.EventChannels.RoleChangedChannel.Publish(change);
        Check(delivered.SequenceEqual(new[] { "typed" }), "typed subscription delivers exactly once");
        plugin.ClearEventSubscriptions();
    }
}
