extern alias sdk;
using CustomPlayerEffects;
using DisplayKit.Elements;
using LabApi.Events.Arguments.PlayerEvents;
using LabApi.Events.Arguments.ServerEvents;
using LabApi.Events.Handlers;
using LabApi.Features;
using LabApi.Features.Console;
using LabApi.Features.Wrappers;
using LabApi.Loader.Features.Paths;
using MEC;
using UserSettings.ServerSpecific;
using PlayerRoles;
using SdkPlayer = sdk::SLForge.SDK.Features.Players.Player;
using SdkPlayers = sdk::SLForge.SDK.Features.Players.Players;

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
    /// <summary>What players who are escaping were.</summary>
    private readonly Dictionary<uint, RoleTypeId> _escapedFrom = [];
    private const string EscapeReason = "scenario";
    private readonly HashSet<uint> _dummies = [];
    /// <summary>Who came with the wave that the server is spawning.</summary>
    private readonly List<Player> _respawned = [];
    private readonly SeenRooms _seenRooms = new();
    private readonly PlayerActions _actions = new();
    private readonly SeenRoles _seenRoles = new();
    private readonly Corpses _corpses = new();
    private readonly Watched _watched = new();
    private PluginLoader? _loader;
    private Newcomers? _newcomers;

    /// <summary>Between looks at the connections and permissions.</summary>
    private const int ConnectionFrames = 15;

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

        Dictionary<string, string> reported = [];
        UnityEngine.PluginMeter.Report = (plugin, operation, ticks) =>
        {
            if (!reported.TryGetValue(plugin, out string? id))
                reported[plugin] = id = $"LabAPI/{plugin}";
            sdk::SLForge.SDK.Plugin.PluginCosts.Report(id, operation, ticks);
        };
        Player.RoleSet = OnRoleSet;
        Aims.Follow();
        Timing.Failed = error =>
        {
            Logger.Write("LabAPI", "ERROR", $"A coroutine failed: {error}");
            UnityEngine.Debug.Tell(UnityEngine.LogType.Exception, error);
        };
        UnityEngine.Debug.Print = (type, text) =>
            Logger.Write(Logger.Running ?? "LabAPI", type == UnityEngine.LogType.Warning ? "WARN" : "ERROR", text);
        ServerConsole.Print = text => Logger.Write(Logger.Running ?? "LabAPI", "INFO", text);
        Subscribe();
        OnServerReady(() =>
        {
            // After a reload the players are here already; one with a role has joined.
            foreach (Player player in Player.List)
            {
                player.Remember();
                foreach (StatusEffectBase effect in player.ReferenceHub.playerEffectsController.AllEffects)
                    _ = effect.Intensity;
                player.IsReady = !player.IsHost && (player.IsDummy || player.Role != RoleTypeId.None);
            }
            _actions.Start();
            _newcomers = new Newcomers(Events);
            _newcomers.Start();
            _corpses.Start();
            _loader = new PluginLoader(Commands);
            _loader.LoadAll();
        });
        RunEvery(Frame, RunFrame);
    }

    private void RunFrame()
    {
        ServerTurn.Flush(error => Logger.Write("LabAPI", "ERROR", $"What a plugin did in an event failed: {error}"));
        MainThread.Update(error => Logger.Write("LabAPI", "ERROR", $"What a plugin had waited for failed: {error}"));
        _newcomers?.Update(ServerTurn.Frame % ConnectionFrames == 0);
        FollowDummies();
        _actions.Update();
        _corpses.Update();
        if (ServerTurn.Frame % ConnectionFrames == 0)
        {
            foreach (Player player in Player.List)
                player.ReadConnection();
            Respawning.WaveManager.Refresh();
            // Events that hold an action can only tell what was known before.
            _ = (GeneratorState.All.Now, TeslaState.All.Now, CameraState.All.Now);
        }
        Timing.Update();
        UnityEngine.Scene.Update();
        AdminToy.Follow();
        _seenRoles.Update();
        _seenRooms.Update();
        _watched.Update();
        DisplayCanvas.Flush(error => Logger.Write("LabAPI", "ERROR", $"A plugin failed when a screen was ready: {error}"));
        ServerSpecificSettingsSync.Update(error => Logger.Write("LabAPI", "ERROR", $"A plugin failed when a player had changed a setting: {error}"));
    }

    public override void OnDisabled()
    {
        _loader?.UnloadAll();
        _loader = null;
        _newcomers?.Stop();
        _newcomers = null;
        MainThread.Forget();
        Corpses.Stop();
        Timing.Clear();
        UnityEngine.Scene.Clear();
        Interactables.Interobjects.DoorUtils.DoorEvents.Forget();
        Mirror.NetworkServer.OnErrorEvent = null;
        global::LabApi.Features.Permissions.PermissionsManager.Forget();
        PlayerRoles.Spectating.SpectatableVisibilityManager.ForgetAll();
        try
        {
            _actions.Stop();
            _seenRoles.Stop();
            DisplayCanvas.DestroyAll();
            ServerSpecificSettingsSync.Clear();
        }
        catch (Exception e) { Logger.Write("LabAPI", "WARN", $"The server could not be told that the plugins are gone: {e.Message}"); }
        AllEvents.Clear();
        _respawned.Clear();
        Room.ForgetAll();
        Aims.ForgetAll();
        ForgetFacility();
        global::LabApi.Features.Stores.CustomDataStore.ForgetAll();
        UnityEngine.PluginMeter.Report = null;
        Player.RoleSet = null;
        Player.Entering = null;
        Player.ForgetAll();
    }

    /// <summary>
    /// The game cannot be used inside SLForge's events, while LabAPI plugins expect to, so each one is
    /// raised right after, in the same order.
    /// </summary>
    private void Subscribe()
    {
        Events.Server.WaitingForPlayersEntered(_ => TryPostToOwner(() =>
        {
            ServerEvents.MapGenerated.Invoke(new(Map.Seed));
            ServerEvents.WaitingForPlayers.Invoke();
        }));
        Events.Server.RoundStarted(_ => TryPostToOwner(ServerEvents.RoundStarted.Invoke));
        Events.Server.RoundRestarted(_ => TryPostToOwner(() =>
        {
            Hazards.SinkholeEnvironmentalHazard.ForgetMade();
            Aims.ForgetAll();
            ForgetFacility();
            _watched.Forget();
            ServerEvents.RoundRestarted.Invoke();
        }));
        Events.Server.RoundEnded(ended => TryPostToOwner(() =>
            ServerEvents.RoundEnded.Invoke(new((RoundSummary.LeadingTeam)ended.Winner))));
        Events.Facility.WarheadDetonated(_ => TryPostToOwner(() => WarheadEvents.Detonated.Invoke(new())));
        // An event may only take note, which is all this does.
        Events.Effect.EffectStateChanged(change =>
        {
            if (Player.Find(change.NetId) is { } player && player.TryGetEffect(change.EffectName, out var effect) && effect.name == change.EffectName)
                effect.Known = change.Intensity;
        });
        Events.Inventory.ItemUseCompleted(used => TryPostToOwner(() =>
        {
            if (Player.Find(used.NetId) is { } player && player.ItemOf((int)used.ItemType, (ushort)used.Serial) is UsableItem item)
                PlayerEvents.UsedItem.Invoke(new PlayerUsedItemEventArgs(player, item));
        }));
        Events.Inventory.ItemSelected(change => TryPostToOwner(() =>
        {
            if (Player.Find(change.NetId) is { } player)
                PlayerEvents.ChangedItem.Invoke(new PlayerChangedItemEventArgs(player,
                    PlayerActions.ItemOf(player, (int)change.PreviousType, (ushort)change.PreviousSerial),
                    PlayerActions.ItemOf(player, (int)change.ItemType, (ushort)change.Serial)));
        }));
        Events.Server.WaveSpawned(wave => TryPostToOwner(() =>
        {
            Player[] players = [.. _respawned.Where(player => !player.IsDestroyed)];
            _respawned.Clear();
            ServerEvents.WaveRespawned.Invoke(new WaveRespawnedEventArgs(RespawnWave.Of((int)wave.Wave), players));
        }));
        new HappenedEvents(Events, action => TryPostToOwner(action)).Subscribe();
        Events.Player.Escaped(escaped => TryPostToOwner(() =>
            Escaped(escaped.NetId, (RoleTypeId)escaped.NewRole, (Escape.EscapeScenarioType)escaped.Scenario)));
        Events.Player.JoinedSnapshot(joined => TryPostToOwner(() =>
        {
            if (!joined.TryGetPlayer(out SdkPlayer player))
                return;
            Player known = Player.Of(player);
            known.Remember();
            known.IsReady = true;
            known.ReadConnection();
            DisplayCanvas.Welcome(known.ReferenceHub);
            ServerSpecificSettingsSync.Welcome(known.ReferenceHub);
            PlayerEvents.PreAuthenticated.Invoke(new PlayerPreAuthenticatedEventArgs(known.UserId, known.IpAddress));
            PlayerEvents.Joined.Invoke(new PlayerJoinedEventArgs(known));
        }));
        Events.Player.Leaving(leaving => TryPostToOwner(() => Left(leaving.NetId)));
        Events.Player.RoleChanged(change => TryPostToOwner(() =>
        {
            var role = (RoleTypeId)change.NewRole;
            if (_raised.Remove((change.NetId, role)) || !change.TryGetPlayer(out SdkPlayer player))
                return;
            Player known = Player.Of(player);
            known.Remember();
            if (ReasonOf(change.ChangeReason) is RoleChangeReason.Respawn or RoleChangeReason.RespawnMiniwave)
                _respawned.Add(known);
            RoleChanged(new PlayerChangedRoleEventArgs(
                known, (RoleTypeId)change.PreviousRole, role, ReasonOf(change.ChangeReason), (RoleSpawnFlags)change.SpawnFlags));
            if (change.ChangeReason == EscapeReason)
            {
                _escapedFrom[change.NetId] = (RoleTypeId)change.PreviousRole;
                if (_actions.CustomEscapes.Remove(change.NetId))
                    Escaped(change.NetId, role, Escape.EscapeScenarioType.Custom);
            }
        }));
    }

    /// <summary>The next map has others.</summary>
    private static void ForgetFacility()
    {
        DoorPlace.ForgetAll();
        Generator.ForgetAll();
        Tesla.ForgetAll();
        Camera.ForgetAll();
        LightsController.ForgetAll();
        Hazard.ForgetAll();
        AdminToy.ForgetAll();
    }

    private void Left(uint netId)
    {
        _raised.RemoveAll(change => change.NetId == netId);
        _escapedFrom.Remove(netId);
        _actions.CustomEscapes.Remove(netId);
        if (Player.Find(netId) is not { } player)
            return;
        // Someone who never got in did not join either.
        if (player.IsReady)
            PlayerEvents.Left.Invoke(new PlayerLeftEventArgs(player));
        player.Leave();
        global::LabApi.Features.Stores.CustomDataStore.Forget(player);
        DisplayCanvas.Forget(player.ReferenceHub);
        ServerSpecificSettingsSync.Forget(player.ReferenceHub);
        PlayerRoles.Spectating.SpectatableVisibilityManager.Forget(player.ReferenceHub);
    }

    /// <summary>Dummies come and go without an event of SLForge. As in the game, none of them "joins".</summary>
    private void FollowDummies()
    {
        IReadOnlyList<SdkPlayer> now = SdkPlayers.Dummies;
        foreach (uint gone in _dummies.Except(now.Select(dummy => dummy.NetId)).ToArray())
        {
            _dummies.Remove(gone);
            Left(gone);
        }
        foreach (SdkPlayer dummy in now)
        {
            if (!_dummies.Add(dummy.NetId))
                continue;
            Player known = Player.Of(dummy);
            known.Remember();
            known.IsReady = true;
        }
    }

    private void Escaped(uint netId, RoleTypeId newRole, Escape.EscapeScenarioType scenario)
    {
        if (_escapedFrom.Remove(netId, out RoleTypeId oldRole) && Player.Find(netId) is { } player)
            PlayerEvents.Escaped.Invoke(new PlayerEscapedEventArgs(player, oldRole, newRole, scenario));
    }

    /// <summary>The server names its reasons itself, and only some of them.</summary>
    internal static RoleChangeReason ReasonOf(string reason) => reason switch
    {
        "role_assigner" => RoleChangeReason.RoundStart,
        "late_join_class_d" or "late_join_spectator" or "late_join_duplicate_dummy" => RoleChangeReason.LateJoin,
        "ntf" or "chaos" => RoleChangeReason.Respawn,
        "ntf_mini" or "chaos_mini" => RoleChangeReason.RespawnMiniwave,
        "death" => RoleChangeReason.Died,
        EscapeReason => RoleChangeReason.Escaped,
        "resurrection" => RoleChangeReason.Revived,
        "forcerole" or "overwatch_on" or "overwatch_off" => RoleChangeReason.RemoteAdmin,
        _ => RoleChangeReason.None,
    };

    private void RoleChanged(PlayerChangedRoleEventArgs change)
    {
        PlayerEvents.ChangedRole.Invoke(change);
        _seenRoles.AskNow();
        RoleTypeId role = change.NewRole.RoleTypeId;
        // SCP-079 has no body, and a handler may have changed the role once more.
        if (role.IsAlive() && role != RoleTypeId.Scp079 && change.Player.Role == role)
            PlayerEvents.Spawned.Invoke(new PlayerSpawnedEventArgs(change.Player, role, change.SpawnFlags.HasFlag(RoleSpawnFlags.UseSpawnpoint)));
    }

    private void OnRoleSet(Player player, RoleTypeId old, RoleChangeReason reason, RoleSpawnFlags flags)
    {
        RoleTypeId role = player.Role;
        _raised.Add((player.NetworkId, role));
        RoleChanged(new PlayerChangedRoleEventArgs(player, old, role, reason, flags));
    }
}
