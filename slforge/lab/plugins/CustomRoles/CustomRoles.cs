using SLForge.SDK.Events;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Plugin;

namespace SLForge.Lab.CustomRoles;

public sealed class CustomRolesConfig
{
    public bool AnnounceChanges { get; set; } = true;
    public float AnnouncementSeconds { get; set; } = 3f;
    public bool AllowForcedChanges { get; set; } = true;
}

/// <summary>
/// Lab participant covering role assignment through the public player API and
/// the after-commit RoleChanged event. It never changes roles from event
/// dispatch; it queues the assignment and resolves the target on the owner.
/// </summary>
public sealed class CustomRoles : Plugin<CustomRolesConfig>
{
    private int assignments;
    private int observedChanges;

    protected override void OnPluginEnabled()
    {
        Events.Player.RoleChanged(OnRoleChanged);
        Commands.RegisterAdmin("lab-role", AdminPermission.ForceclassWithoutRestrictions, OnForceRole);
        Commands.RegisterPublic("lab-roles-status", OnStatus);
        Log.Info("lab.custom-roles enabled");
    }

    protected override void OnPluginDisabled()
        => Log.Info($"lab.custom-roles disabled; assignments={assignments} observedChanges={observedChanges}");

    private void OnRoleChanged(RoleChangedEvent e)
    {
        observedChanges++;
        Log.Info($"lab.custom-roles observed role change {e.PreviousRole} -> {e.NewRole} for connection {e.ConnectionId}.");
        if (!Config.AnnounceChanges) return;
        _ = RunOnServerAsync(() =>
        {
            if (e.TryGetPlayer(out Player player) && player.IsAlive)
                player.TrySendBroadcast($"Role changed: {e.PreviousRole} -> {e.NewRole}", Math.Max(1f, Config.AnnouncementSeconds));
        });
    }

    private string OnStatus(PluginCommandContext command)
        => $"lab.custom-roles assignments={assignments} observedChanges={observedChanges}";

    private string OnForceRole(PluginCommandContext command)
    {
        if (!Config.AllowForcedChanges)
            return "forced role changes are disabled by config";
        if (command.Args.Count != 2 || string.IsNullOrWhiteSpace(command.Args[1]))
            return "usage: lab-role <RoleTypeId> <player-query|all>";
        if (!Enum.TryParse<RoleTypeId>(command.Args[0], true, out RoleTypeId role) || !Enum.IsDefined(role))
            return $"unknown role '{command.Args[0]}'";
        string query = command.Args[1];

        bool queued = TryPostToOwner(() =>
        {
            if (query.Equals("all", StringComparison.OrdinalIgnoreCase))
            {
                foreach (Player player in Player.List)
                {
                    if (player.TrySetRole(role)) assignments++;
                }
                Log.Info($"lab.custom-roles role={role} requested for all players.");
                return;
            }

            if (!Player.TryGet(query, out Player target))
            {
                Log.Warn($"lab.custom-roles target '{query}' was not found.");
                return;
            }
            bool ok = target.TrySetRole(role);
            if (ok) assignments++;
            Log.Info($"lab.custom-roles target='{query}' role={role} result={ok}");
        });
        return queued ? $"lab-role queued ({role} -> '{query}')" : "lab-role queue rejected";
    }
}
