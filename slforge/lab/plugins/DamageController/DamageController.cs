using SLForge.NextGen.Runtime.Hosting;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

namespace SLForge.Lab.DamageController;

public sealed class DamageConfig
{
    public double Scale { get; set; } = 0.5;
    public double CancelAtOrAbove { get; set; } = 0;
    public bool EnableNextGenRegistration { get; set; } = true;
    public double NextGenScale { get; set; } = 1.0;
}

/// <summary>
/// Lab participant covering staged damage mutation and cancellation through the
/// public SDK Hurting event, plus the optional, supported NextGen BeforeDamage
/// registration when the host publishes it. The NextGen scale defaults to 1.0 so
/// a host that dispatches both routes does not apply the multiplier twice.
/// Zero and the -1 instant-kill sentinel are never rescaled.
/// </summary>
public sealed class DamageController : Plugin<DamageConfig>
{
    private IDisposable? nextGenRegistration;
    private bool nextGenAvailable;
    private int adjusted;
    private int cancelled;
    private int nextGenHandled;
    private int nextGenFaults;

    protected override void OnPluginEnabled()
    {
        Events.Player.Hurting(OnHurting, priority: 10);
        Commands.RegisterPublic("lab-damage-status", OnStatus);
        if (Config.EnableNextGenRegistration)
            RegisterNextGen();
        Log.Info($"lab.damage-controller enabled; scale={Config.Scale} cancelAtOrAbove={Config.CancelAtOrAbove} " +
                 $"nextGenRequested={Config.EnableNextGenRegistration} nextGenAvailable={nextGenAvailable}");
    }

    protected override void OnPluginDisabled()
    {
        nextGenRegistration?.Dispose();
        nextGenRegistration = null;
        nextGenAvailable = false;
        Log.Info($"lab.damage-controller disabled; adjusted={adjusted} cancelled={cancelled} " +
                 $"nextGenHandled={nextGenHandled} nextGenFaults={nextGenFaults}");
    }

    private void OnHurting(BeforeDamageEvent e)
    {
        if (e.IsInstantKill) return;
        if (e.Damage <= 0) return;

        if (Config.CancelAtOrAbove > 0 && e.Damage >= Config.CancelAtOrAbove)
        {
            e.Cancel();
            cancelled++;
            return;
        }

        double scale = Config.Scale > 0 ? Config.Scale : 1.0;
        if (scale == 1.0) return;
        e.Damage = e.Damage * scale;
        adjusted++;
    }

    private void RegisterNextGen()
    {
        try
        {
            INextGenPluginRegistration registration = Context.Services.Get<INextGenPluginRegistration>();
            if (!registration.BeforeDamageAvailable)
            {
                Log.Info("NextGen BeforeDamage route is not available in this host.");
                return;
            }
            nextGenRegistration = registration.RegisterBeforeDamage(OnNextGenBeforeDamage, priority: 10,
                handlerName: "lab.damage-controller");
            nextGenAvailable = true;
            Log.Info("lab.damage-controller registered NextGen BeforeDamage handler.");
        }
        catch (Exception error)
        {
            // NextGen may be OFF or an older host may not publish the service.
            Log.Info($"NextGen registration unavailable: {error.GetType().Name}: {error.Message}");
        }
    }

    private void OnNextGenBeforeDamage(SLForge.NextGen.Contracts.BeforeDamageArgs args)
    {
        try
        {
            if (args.IsCancelled || args.Amount <= 0) return;

            if (Config.CancelAtOrAbove > 0 && args.Amount >= Config.CancelAtOrAbove)
            {
                args.Cancel("lab.damage-controller threshold");
                nextGenHandled++;
                return;
            }

            double scale = Config.NextGenScale > 0 ? Config.NextGenScale : 1.0;
            if (scale == 1.0) return;
            args.Amount *= scale;
            nextGenHandled++;
        }
        catch (Exception error)
        {
            nextGenFaults++;
            Log.Error($"lab.damage-controller NextGen handler fault: {error.GetType().Name}: {error.Message}");
            throw;
        }
    }

    private string OnStatus(PluginCommandContext command)
        => $"lab.damage-controller scale={Config.Scale} cancelAtOrAbove={Config.CancelAtOrAbove} adjusted={adjusted} " +
           $"cancelled={cancelled} nextGenRequested={Config.EnableNextGenRegistration} " +
           $"nextGenAvailable={nextGenAvailable} nextGenHandled={nextGenHandled} nextGenFaults={nextGenFaults}";
}
