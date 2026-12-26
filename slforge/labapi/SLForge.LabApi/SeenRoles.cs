extern alias sdk;
using System.Diagnostics;
using LabApi.Events.Arguments.PlayerEvents;
using LabApi.Events.Handlers;
using LabApi.Features.Console;
using LabApi.Features.Wrappers;
using PlayerRoles;
using PlayerRoles.FirstPersonControl.NetworkMessages;
using SdkRole = sdk::SLForge.SDK.Features.Roles.RoleTypeId;

namespace SLForge.LabApi;

/// <summary>
/// Asks plugins through <c>RoleSyncEvent</c> which role each player sees of each other one, and through
/// <c>ValidatedVisibility</c> whether they see them at all. The game
/// asks whenever it sends positions; here it is ten times a second, and after every role change.
/// </summary>
internal sealed class SeenRoles
{
    private static readonly TimeSpan Interval = TimeSpan.FromSeconds(0.1);

    /// <summary>Who has been told another role than the real one, by player and viewer.</summary>
    private readonly HashSet<(Player Target, Player Viewer)> _told = [];
    private long _asked;
    private bool _isDue;
    private string? _lastError;

    public void AskNow() => _isDue = true;

    public void Update()
    {
        if (!FpcServerPositionDistributor.IsRoleSyncUsed && !PlayerEvents.ValidatedVisibility.IsUsed && _told.Count == 0)
            return;
        if (!_isDue && Stopwatch.GetElapsedTime(_asked) < Interval)
            return;
        (_asked, _isDue) = (Stopwatch.GetTimestamp(), false);

        _told.RemoveWhere(pair => pair.Target.IsDestroyed || pair.Viewer.IsDestroyed);
        Player[] players = [.. Player.List.Where(player => player.IsReady && !player.IsHost)];
        foreach (Player target in players)
        {
            RoleTypeId role = target.Role;
            // Only someone with a body can look like someone else.
            if (!role.IsAlive() || role == RoleTypeId.Scp079)
            {
                _told.RemoveWhere(pair => pair.Target == target);
                continue;
            }
            foreach (Player viewer in players)
            {
                if (viewer != target && !viewer.IsDummy)
                    Ask(target, viewer, role);
            }
        }
    }

    public void Stop()
    {
        FpcServerPositionDistributor.Forget();
        foreach (var (target, viewer) in _told)
            target.Sdk.TryResetFakeRoleFor(viewer.Sdk);
        _told.Clear();
    }

    private void Ask(Player target, Player viewer, RoleTypeId role)
    {
        RoleTypeId seen = role;
        byte? unit = null;
        try { seen = FpcServerPositionDistributor.RoleFor(target.ReferenceHub, viewer.ReferenceHub, role, out unit); }
        catch (Exception e)
        {
            // It would come ten times a second for every pair.
            string error = e.ToString();
            if (error != _lastError)
                Logger.Write("LabAPI", "ERROR", $"A plugin failed in RoleSyncEvent: {_lastError = error}");
        }

        if (PlayerEvents.ValidatedVisibility.IsUsed)
        {
            PlayerValidatedVisibilityEventArgs sight = new(viewer, target);
            PlayerEvents.ValidatedVisibility.Invoke(sight);
            if (!sight.IsVisible)
                (seen, unit) = (RoleTypeId.Spectator, null);
        }

        // The server ends it by itself when the role changes, so it is told again each time.
        if (seen != role && seen != RoleTypeId.None)
        {
            if (target.Sdk.TrySetFakeRoleFor(viewer.Sdk, (SdkRole)seen, unit))
                _told.Add((target, viewer));
        }
        else if (_told.Remove((target, viewer)))
            target.Sdk.TryResetFakeRoleFor(viewer.Sdk);
    }
}
