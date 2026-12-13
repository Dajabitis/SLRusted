using SLForge.SDK;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

// A minimal but complete SLForge plugin: typed config, typed events with
// incarnation-safe resolution, a permission-gated command, periodic work
// bound to the plugin lifetime, and player messaging. Everything here runs
// on the host's owner thread or is queued onto it; no Harmony, no Unity.
public sealed class HelloConfig
{
    public bool GiveMedkitOnJoin { get; set; } = true;
    public string WelcomeText { get; set; } = "Welcome to the server!";
    public int HealWaveSeconds { get; set; } = 30;
}

public sealed class HelloPlugin : Plugin<HelloConfig>
{
    protected override void OnPluginEnabled()
    {
        Log.Info($"enabled: medkit={Config.GiveMedkitOnJoin}, heal every {Config.HealWaveSeconds}s");

        // Typed events: handlers run before the legacy virtuals, priority order.
        Events.PlayerJoined(e =>
        {
            Log.Info($"player #{e.PlayerId} joined (conn {e.ConnectionId})");
            _ = RunOnServerAsync(() =>
            {
                // Re-resolve inside the owner command: incarnation-checked, so a
                // reused connection ID can never receive this player's welcome.
                if (!e.TryGetPlayer(out var player)) return;
                if (Config.GiveMedkitOnJoin)
                    player.Inventory.Give(ItemTypeId.Medkit);
                player.SendBroadcast(Config.WelcomeText);
            });
        });

        Events.RoleChanged(e =>
        {
            Log.Info($"role: {e.PreviousRole} -> {e.NewRole} (flags {e.SpawnFlags})");
        });

        // Damage tuning hook: halve any ordinary (positive) damage amount;
        // the -1 instant-kill sentinel and zero damage pass through untouched.
        Events.BeforeDamage(e =>
        {
            if (e.Damage > 0) e.SetDamage(e.Damage * 0.5);
        }, priority: 10);

        // Permission-gated command on every surface (RA, server console, client console, Query).
        // Live Game API is unavailable inside the handler, so the player
        // lookup itself is queued onto the owner thread.
        Commands.Register("hello", ctx =>
        {
            if (ctx.Args.Count == 0) return "Usage: hello [player]";
            var name = ctx.Args[0];
            _ = RunOnServerAsync(() =>
            {
                if (Players.TryFind(name, out var target))
                    target.SendBroadcast($"Hello, {target.Nickname}!");
            });
            return "greeted";
        }, permission: "Broadcasting");

        // Periodic work bound to this generation: auto-cancelled on unload/reload.
        RunEvery(TimeSpan.FromSeconds(Math.Max(1, Config.HealWaveSeconds)), () =>
        {
            foreach (var player in Players.List)
            {
                if (player.Role.IsAlive && player.Role.Type is RoleTypeId.Scp049 or RoleTypeId.Scp3114)
                    player.TryHeal(5f);
            }
        });
    }

    public override void OnDisabled() => Log.Info("disabled");
}
