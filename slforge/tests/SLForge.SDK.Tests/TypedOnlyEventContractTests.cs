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

        // Typed methods plus grouped ItemUse/Reload facets are the sole registration surface.
        Check(typeof(IPluginEvents).GetMethods().All(static m =>
                !m.IsGenericMethod && m.Name != "Subscribe" &&
                m.Name is not ("ItemUseStarted" or "ItemUseActivated" or "ItemUseCompleted" or "ItemUseCancelled"
                    or "ReloadStarted" or "ReloadCompleted" or "ReloadCancelled")),
            "IPluginEvents exposes no declarative Subscribe or flat grouped aliases");
        Check(typeof(IPluginEvents).GetProperty("ItemUse") is not null &&
            typeof(IPluginEvents).GetProperty("Reload") is not null,
            "grouped ItemUse/Reload subscription facets remain");

        // No implicit callback without a typed subscription; one typed subscription delivers exactly once.
        var plugin = new CountingPlugin();
        var delivered = new List<string>();
        var change = new RoleChangedEvent(ConnectionId, NetId, PlayerId, RoleTypeId.ClassD,
            RoleTypeId.Scientist, RoleSpawnFlags.None, 7);
        plugin.DispatchRoleChangedTyped(change);
        Check(delivered.Count == 0, "unsubscribed plugin receives no implicit callback");
        using var token = plugin.Events.RoleChanged(_ => delivered.Add("typed"), priority: 3);
        plugin.DispatchRoleChangedTyped(change);
        Check(delivered.SequenceEqual(new[] { "typed" }), "typed subscription delivers exactly once");
        plugin.ClearEventSubscriptions();
    }
}
