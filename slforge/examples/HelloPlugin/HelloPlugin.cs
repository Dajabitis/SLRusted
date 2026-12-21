using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Plugin;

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
        int interval = Math.Max(1, Config.HealWaveSeconds);
        Log.Info($"enabled: medkit={Config.GiveMedkitOnJoin}, heal every {interval}s");

        // Joined supplies a live player in the next safe owner phase.
        Events.Player.Joined(ev =>
        {
            var player = ev.Player;
            player.Broadcast(Config.WelcomeText, 5);
            if (Config.GiveMedkitOnJoin && player.IsAlive)
                player.Inventory.Add(ItemTypeId.Medkit);
        });

        Events.Player.RoleChanged(ev => Log.Info($"role: {ev.PreviousRole} -> {ev.NewRole}"));

        // A decision is synchronous. Keep zero and the instant-kill sentinel intact.
        Events.Player.Hurting(ev =>
        {
            if (ev.Damage > 0) ev.Damage *= 0.5;
        }, priority: 10);

        // A command must reply before a live lookup is safe. Report admission, not delivery.
        Commands.RegisterAdmin("hello", AdminPermission.Broadcasting, ctx =>
        {
            string query = string.Join(" ", ctx.Args).Trim();
            if (query.Length == 0) return "Usage: hello <player>";
            return TryPostToOwner(() =>
            {
                if (Player.Find(query) is { } target)
                    target.Broadcast($"Hello, {target.Nickname}!");
                else
                    Log.Warn("No unique player matched the greeting.");
            }) ? "Greeting queued." : "Greeting not queued.";
        });

        // The plugin lifetime owns this timer and all subscriptions above.
        RunEvery(TimeSpan.FromSeconds(interval), () =>
        {
            foreach (var player in Player.List)
            {
                var role = player.Role.Read();
                if (role.IsAlive && role.Type is RoleTypeId.Scp049 or RoleTypeId.Scp3114)
                    player.Heal(5);
            }
        });
    }

    public override void OnDisabled() => Log.Info("disabled");
}
