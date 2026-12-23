using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

namespace SLForge.Lab.FaultInjection;

public sealed class FaultConfig
{
    public bool EnableFaultInjection { get; set; } = true;
    public double TimerDelaySeconds { get; set; } = 2.0;
}

/// <summary>
/// Lab participant that deliberately raises exceptions from different public
/// surfaces: command dispatch, an event callback, queued owner work, a timer and
/// OnDisabled. The host is expected to contain each fault and retire the
/// generation without disturbing other plugins. Arming is explicit.
/// </summary>
public sealed class FaultInjection : Plugin<FaultConfig>
{
    private int throwOnNextEvent;
    private int throwOnNextHurting;
    private int throwOnDisable;
    private IDisposable? timer;
    private int commandFaults;
    private int eventFaults;
    private int hurtingFaults;
    private int ownerFaults;
    private int timerFaults;
    private int disableFaults;

    protected override void OnPluginEnabled()
    {
        Events.Server.RoundStarted(OnRoundStarted);
        Events.Player.Joined(OnJoined);
        Events.Player.Hurting(OnHurting, priority: 1);
        Commands.RegisterAdmin("lab-fault-command", AdminPermission.ServerConsoleCommands, OnCommandFault);
        Commands.RegisterAdmin("lab-fault-arm-event", AdminPermission.ServerConsoleCommands, OnArmEvent);
        Commands.RegisterAdmin("lab-fault-arm-hurting", AdminPermission.ServerConsoleCommands, OnArmHurting);
        Commands.RegisterAdmin("lab-fault-owner", AdminPermission.ServerConsoleCommands, OnOwnerFault);
        Commands.RegisterAdmin("lab-fault-timer", AdminPermission.ServerConsoleCommands, OnTimerFault);
        Commands.RegisterAdmin("lab-fault-arm-disable", AdminPermission.ServerConsoleCommands, OnArmDisable);
        Commands.RegisterPublic("lab-fault-status", OnStatus);
        Log.Info("lab.fault-injection enabled; all faults require an explicit command");
    }

    protected override void OnPluginDisabled()
    {
        timer?.Dispose();
        timer = null;
        bool shouldThrow = Interlocked.Exchange(ref throwOnDisable, 0) == 1;
        if (shouldThrow)
        {
            disableFaults++;
            throw new InvalidOperationException("lab fault injected in OnDisabled");
        }
        Log.Info($"lab.fault-injection disabled; command={commandFaults} event={eventFaults} " +
                 $"hurting={hurtingFaults} owner={ownerFaults} timer={timerFaults} disable={disableFaults}");
    }

    private string RequiresArmed(PluginCommandContext command)
        => Config.EnableFaultInjection ? "ready" : "fault injection is disabled by config";

    private string OnCommandFault(PluginCommandContext command)
    {
        string gate = RequiresArmed(command);
        if (gate != "ready") return gate;
        commandFaults++;
        throw new InvalidOperationException("lab fault injected in command handler");
    }

    private string OnArmEvent(PluginCommandContext command)
    {
        string gate = RequiresArmed(command);
        if (gate != "ready") return gate;
        Interlocked.Exchange(ref throwOnNextEvent, 1);
        return "lab-fault-arm-event armed; the next RoundStarted or Joined callback throws";
    }

    private string OnArmHurting(PluginCommandContext command)
    {
        string gate = RequiresArmed(command);
        if (gate != "ready") return gate;
        Interlocked.Exchange(ref throwOnNextHurting, 1);
        return "lab-fault-arm-hurting armed; the next damage decision callback throws";
    }

    private string OnOwnerFault(PluginCommandContext command)
    {
        string gate = RequiresArmed(command);
        if (gate != "ready") return gate;
        bool queued = TryPostToOwner(() =>
        {
            ownerFaults++;
            throw new InvalidOperationException("lab fault injected in queued owner work");
        });
        return queued ? "lab-fault-owner queued; the owner drain throws" : "lab-fault-owner queue rejected";
    }

    private string OnTimerFault(PluginCommandContext command)
    {
        string gate = RequiresArmed(command);
        if (gate != "ready") return gate;
        if (timer is not null)
            return "a fault timer is already scheduled";
        double delay = double.IsFinite(Config.TimerDelaySeconds)
            ? Math.Clamp(Config.TimerDelaySeconds, 0.25, 60)
            : 2.0;
        timer = RunOnce(TimeSpan.FromSeconds(delay), () =>
        {
            timerFaults++;
            throw new InvalidOperationException("lab fault injected in timer callback");
        });
        return $"lab-fault-timer scheduled in {delay:0.##}s";
    }

    private string OnArmDisable(PluginCommandContext command)
    {
        string gate = RequiresArmed(command);
        if (gate != "ready") return gate;
        Interlocked.Exchange(ref throwOnDisable, 1);
        return "lab-fault-arm-disable armed; the next OnDisabled throws";
    }

    private void OnRoundStarted(RoundStartedEvent e) => MaybeThrowFromEvent("RoundStarted");

    private void OnJoined(PlayerJoinedEvent e) => MaybeThrowFromEvent("Joined");

    private void OnHurting(BeforeDamageEvent e)
    {
        if (Interlocked.Exchange(ref throwOnNextHurting, 0) != 1) return;
        hurtingFaults++;
        throw new InvalidOperationException("lab fault injected in Hurting decision callback");
    }

    private void MaybeThrowFromEvent(string eventName)
    {
        if (Interlocked.Exchange(ref throwOnNextEvent, 0) != 1) return;
        eventFaults++;
        throw new InvalidOperationException($"lab fault injected in {eventName} event callback");
    }

    private string OnStatus(PluginCommandContext command)
        => $"lab.fault-injection armed={Volatile.Read(ref throwOnNextEvent)} armedHurting={Volatile.Read(ref throwOnNextHurting)} " +
           $"armedDisable={Volatile.Read(ref throwOnDisable)} timerPending={timer is not null} command={commandFaults} " +
           $"event={eventFaults} hurting={hurtingFaults} owner={ownerFaults} timer={timerFaults} disable={disableFaults}";
}
