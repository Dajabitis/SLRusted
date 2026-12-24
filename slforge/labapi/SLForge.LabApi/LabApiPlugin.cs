extern alias sdk;
using DisplayKit.Elements;
using LabApi.Events.Arguments.PlayerEvents;
using LabApi.Events.Handlers;
using LabApi.Features.Console;
using LabApi.Features.Wrappers;
using LabApi.Loader.Features.Paths;
using MEC;
using PlayerRoles;
using SdkPlayer = sdk::SLForge.SDK.Features.Players.Player;

namespace SLForge.LabApi;

/// <summary>
/// Runs LabAPI plugins as one SLForge plugin: loads them from <c>LabAPI/plugins</c>, raises LabAPI's
/// events from the server's, and drives their coroutines.
/// </summary>
public sealed class LabApiPlugin : sdk::SLForge.SDK.Plugin.Plugin
{
    /// <summary>One update a frame at 60 FPS, as on the game's own server.</summary>
    private static readonly TimeSpan Frame = TimeSpan.FromSeconds(1.0 / 60);

    /// <summary>Role changes that <see cref="Player.SetRole"/> has raised already.</summary>
    private readonly List<(uint NetId, RoleTypeId Role)> _raised = [];
    private PluginLoader? _loader;

    public override string Name => "LabAPI";
    public override string Description => "Runs LabAPI plugins";

    public override void OnEnabled()
    {
        // <app folder>/SLForge/configs/<port>/<plugin>
        DirectoryInfo? scope = ConfigurationDirectory is { } own ? new DirectoryInfo(own).Parent : null;
        if (scope?.Parent?.Parent?.Parent is not { } root || !ushort.TryParse(scope.Name, out ushort port))
            throw new InvalidOperationException("Install the LabAPI bridge in SLForge/plugins/<port>, not in global");
        Server.Port = port;
        PathManager.Use(Path.Combine(root.FullName, "LabAPI"));

        Player.RoleSet = OnRoleSet;
        Timing.Failed = error => Logger.Write("LabAPI", "ERROR", $"A coroutine failed: {error}");
        Subscribe();
        OnServerReady(() =>
        {
            // After a reload the players are here already; one with a role has joined.
            foreach (Player player in Player.List)
            {
                player.Remember();
                player.IsReady = !player.IsHost && player.Role != RoleTypeId.None;
            }
            _loader = new PluginLoader(Commands);
            _loader.LoadAll();
        });
        RunEvery(Frame, Timing.Update);
    }

    public override void OnDisabled()
    {
        _loader?.UnloadAll();
        _loader = null;
        Timing.KillCoroutines();
        try { DisplayCanvas.DestroyAll(); }
        catch (Exception e) { Logger.Write("LabAPI", "WARN", $"Texts on screens could not be removed: {e.Message}"); }
        PlayerEvents.Clear();
        ServerEvents.Clear();
        Player.RoleSet = null;
        Player.ForgetAll();
    }

    /// <summary>
    /// The game cannot be used inside SLForge's events, while LabAPI plugins expect to, so each one is
    /// raised right after, in the same order.
    /// </summary>
    private void Subscribe()
    {
        Events.Server.WaitingForPlayersEntered(_ => TryPostToOwner(ServerEvents.WaitingForPlayers.Invoke));
        Events.Server.RoundStarted(_ => TryPostToOwner(ServerEvents.RoundStarted.Invoke));
        Events.Server.RoundRestarted(_ => TryPostToOwner(ServerEvents.RoundRestarted.Invoke));
        Events.Player.JoinedSnapshot(joined => TryPostToOwner(() =>
        {
            if (!joined.TryGetPlayer(out SdkPlayer player))
                return;
            Player known = Player.Of(player);
            known.Remember();
            known.IsReady = true;
            PlayerEvents.Joined.Invoke(new PlayerJoinedEventArgs(known));
        }));
        Events.Player.Leaving(leaving => TryPostToOwner(() =>
        {
            _raised.RemoveAll(change => change.NetId == leaving.NetId);
            if (Player.Find(leaving.NetId) is not { } player)
                return;
            // Someone who never got in did not join either.
            if (player.IsReady)
                PlayerEvents.Left.Invoke(new PlayerLeftEventArgs(player));
            player.Leave();
            DisplayCanvas.Forget(player.ReferenceHub);
        }));
        Events.Player.RoleChanged(change => TryPostToOwner(() =>
        {
            var role = (RoleTypeId)change.NewRole;
            if (_raised.Remove((change.NetId, role)) || !change.TryGetPlayer(out SdkPlayer player))
                return;
            Player known = Player.Of(player);
            known.Remember();
            PlayerEvents.ChangedRole.Invoke(new PlayerChangedRoleEventArgs(
                known, (RoleTypeId)change.PreviousRole, role, ReasonOf(change.ChangeReason), (RoleSpawnFlags)change.SpawnFlags));
        }));
    }

    /// <summary>The server names its reasons itself, and only some of them.</summary>
    private static RoleChangeReason ReasonOf(string reason) => reason switch
    {
        "role_assigner" => RoleChangeReason.RoundStart,
        "late_join_class_d" or "late_join_spectator" or "late_join_duplicate_dummy" => RoleChangeReason.LateJoin,
        "ntf" or "chaos" => RoleChangeReason.Respawn,
        "ntf_mini" or "chaos_mini" => RoleChangeReason.RespawnMiniwave,
        "death" => RoleChangeReason.Died,
        "scenario" => RoleChangeReason.Escaped,
        "resurrection" => RoleChangeReason.Revived,
        "forcerole" or "overwatch_on" or "overwatch_off" => RoleChangeReason.RemoteAdmin,
        _ => RoleChangeReason.None,
    };

    private void OnRoleSet(Player player, RoleTypeId old, RoleChangeReason reason, RoleSpawnFlags flags)
    {
        RoleTypeId role = player.Role;
        _raised.Add((player.NetworkId, role));
        PlayerEvents.ChangedRole.Invoke(new PlayerChangedRoleEventArgs(player, old, role, reason, flags));
    }
}
