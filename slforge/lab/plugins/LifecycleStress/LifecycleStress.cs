using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

namespace SLForge.Lab.LifecycleStress;

public sealed class LifecycleStressConfig
{
    public double TickSeconds { get; set; } = 1.0;
    public int BackgroundDelayMilliseconds { get; set; } = 250;
    public bool EnableTimer { get; set; } = true;
    public bool EnableBackgroundWork { get; set; } = true;
}

/// <summary>
/// Lab participant that holds several kinds of generation-bound resources:
/// an event subscription, a repeating timer, queued owner work and a background
/// task cancelled by LifetimeToken. The host retires these on reload/unload.
/// </summary>
public sealed class LifecycleStress : Plugin<LifecycleStressConfig>
{
    private IDisposable? tickTimer;
    private IDisposable? roundRestartSubscription;
    private Task? backgroundTask;
    private int starts;
    private int ticks;
    private int queuedTicks;
    private int observedRestarts;
    private int backgroundTicks;

    protected override void OnPluginEnabled()
    {
        starts++;
        double seconds = double.IsFinite(Config.TickSeconds) ? Math.Clamp(Config.TickSeconds, 0.25, 60) : 1.0;
        int delayMs = Math.Clamp(Config.BackgroundDelayMilliseconds, 50, 60000);

        roundRestartSubscription = Events.Server.RoundRestarted(_ => Interlocked.Increment(ref observedRestarts));
        if (Config.EnableTimer)
        {
            tickTimer = RunEvery(TimeSpan.FromSeconds(seconds), () =>
            {
                Interlocked.Increment(ref ticks);
                Log.Debug($"lab.lifecycle-stress tick={Volatile.Read(ref ticks)}");
            });
        }
        _ = RunOnServerAsync(() => Interlocked.Increment(ref queuedTicks));

        if (Config.EnableBackgroundWork)
            backgroundTask = Task.Run(() => BackgroundLoopAsync(delayMs));

        Commands.RegisterPublic("lab-stress-status", OnStatus);
        Log.Info($"lab.lifecycle-stress enabled; start={starts} tickSeconds={seconds:0.##} background={Config.EnableBackgroundWork}");
    }

    protected override void OnPluginDisabled()
    {
        tickTimer?.Dispose();
        tickTimer = null;
        roundRestartSubscription?.Dispose();
        roundRestartSubscription = null;
        Log.Info($"lab.lifecycle-stress disabled; starts={starts} ticks={Volatile.Read(ref ticks)} " +
                 $"queued={Volatile.Read(ref queuedTicks)} background={Volatile.Read(ref backgroundTicks)} " +
                 $"restarts={Volatile.Read(ref observedRestarts)}");
    }

    private async Task BackgroundLoopAsync(int delayMs)
    {
        try
        {
            while (!LifetimeToken.IsCancellationRequested)
            {
                await Task.Delay(delayMs, LifetimeToken);
                Interlocked.Increment(ref backgroundTicks);
            }
        }
        catch (OperationCanceledException)
        {
            // Expected during reload/unload: LifetimeToken is cancelled by the host.
        }
    }

    private string OnStatus(PluginCommandContext command)
        => $"lab.lifecycle-stress starts={starts} ticks={Volatile.Read(ref ticks)} queued={Volatile.Read(ref queuedTicks)} " +
           $"background={Volatile.Read(ref backgroundTicks)} restarts={Volatile.Read(ref observedRestarts)} " +
           $"tickTaskCompleted={backgroundTask?.IsCompleted.ToString() ?? "none"}";
}
