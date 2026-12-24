using SLForge.SDK.Events;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

namespace SLForge.Lab.RoundManager;

public sealed class RoundManagerConfig
{
    public bool AnnounceTransitions { get; set; } = true;
    public float AnnouncementSeconds { get; set; } = 4f;
}

/// <summary>
/// Lab participant covering round state, forced starts, ending cancellation,
/// sphere-wave requests and the informational round lifecycle events.
/// </summary>
public sealed class RoundManager : Plugin<RoundManagerConfig>
{
    private int starts;
    private int ends;
    private int statusReads;

    protected override void OnPluginEnabled()
    {
        Events.Server.RoundStarted(OnRoundStarted);
        Events.Server.RoundEnded(OnRoundEnded);
        Events.Server.RoundRestartRequested(OnRoundRestartRequested);
        Events.Server.RoundRestarted(OnRoundRestarted);

        Commands.RegisterAdmin("lab-round-status", AdminPermission.RoundEvents, OnStatus);
        Commands.RegisterAdmin("lab-round-lock", AdminPermission.RoundEvents, OnLock);
        Commands.RegisterAdmin("lab-round-start", AdminPermission.RoundEvents, OnStart);
        Commands.RegisterAdmin("lab-round-cancel-ending", AdminPermission.RoundEvents, OnCancelEnding);
        Commands.RegisterAdmin("lab-round-wave", AdminPermission.RespawnEvents, OnWave);
        Log.Info("lab.round-manager enabled");
    }

    public override void OnDisabled()
        => Log.Info($"lab.round-manager disabled; starts={starts} ends={ends} statusReads={statusReads}");

    private void OnRoundStarted(RoundStartedEvent e)
    {
        starts++;
        Log.Info("lab.round-manager observed RoundStarted.");
        Announce("Round started.");
    }

    private void OnRoundEnded(RoundEndedEvent e)
    {
        ends++;
        Log.Info("lab.round-manager observed RoundEnded.");
        Announce("Round ended.");
    }

    private void OnRoundRestartRequested(RoundRestartRequestedEvent e)
        => Log.Info("lab.round-manager observed RoundRestartRequested.");

    private void OnRoundRestarted(RoundRestartedEvent e)
        => Log.Info("lab.round-manager observed RoundRestarted.");

    private void Announce(string text)
    {
        if (!Config.AnnounceTransitions) return;
        // Informational callbacks must not touch the live game API.
        _ = RunOnServerAsync(() =>
        {
            bool sent = Server.TryBroadcast(text, Math.Max(1f, Config.AnnouncementSeconds));
            Log.Debug($"lab.round-manager announcement sent={sent}.");
        });
    }

    private string OnStatus(PluginCommandContext command)
    {
        bool queued = TryPostToOwner(() =>
        {
            RoundSnapshot state = Round.State;
            statusReads++;
            Log.Info($"lab.round-manager state started={state.IsStarted} summary={state.IsSummaryActive} " +
                     $"locked={state.IsLocked} elapsed={state.ElapsedSeconds?.ToString("0.0") ?? "n/a"}");
        });
        return queued ? "lab-round-status queued" : "lab-round-status queue rejected";
    }

    private string OnLock(PluginCommandContext command)
    {
        if (command.Args.Count != 1 || command.Args[0] is not ("on" or "off"))
            return "usage: lab-round-lock on|off";
        bool locked = command.Args[0] == "on";
        bool queued = TryPostToOwner(() =>
        {
            bool ok = Round.TrySetLocked(locked);
            Log.Info($"lab.round-manager lock requested={locked} result={ok}");
        });
        return queued ? $"lab-round-lock queued ({command.Args[0]})" : "lab-round-lock queue rejected";
    }

    private string OnStart(PluginCommandContext command)
    {
        if (command.Args.Count != 0)
            return "usage: lab-round-start";
        bool queued = TryPostToOwner(() =>
        {
            bool ok = Round.TryForceStart();
            Log.Info($"lab.round-manager force start result={ok}");
        });
        return queued ? "lab-round-start queued" : "lab-round-start queue rejected";
    }

    private string OnCancelEnding(PluginCommandContext command)
    {
        if (command.Args.Count != 0)
            return "usage: lab-round-cancel-ending";
        bool queued = TryPostToOwner(() =>
        {
            bool ok = Round.TryCancelEnding();
            Log.Info($"lab.round-manager cancel ending result={ok}");
        });
        return queued ? "lab-round-cancel-ending queued" : "lab-round-cancel-ending queue rejected";
    }

    private string OnWave(PluginCommandContext command)
    {
        if (command.Args.Count != 1)
            return "usage: lab-round-wave <ntf|chaos|ntfmini|chaosmini>";
        WaveType? wave = command.Args[0].ToLowerInvariant() switch
        {
            "ntf" => WaveType.Ntf,
            "chaos" => WaveType.Chaos,
            "ntfmini" => WaveType.NtfMini,
            "chaosmini" => WaveType.ChaosMini,
            _ => null,
        };
        if (wave is not { } requested) return "usage: lab-round-wave <ntf|chaos|ntfmini|chaosmini>";
        bool queued = TryPostToOwner(() =>
        {
            bool ok = Respawn.TryRequestWave(requested);
            Log.Info($"lab.round-manager wave={requested} requested result={ok}");
        });
        return queued ? $"lab-round-wave queued ({requested})" : "lab-round-wave queue rejected";
    }
}
