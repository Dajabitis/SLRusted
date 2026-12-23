using System.Globalization;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

namespace SLForge.Lab.AdminTools;

public sealed class AdminToolsConfig
{
    public float HealAmount { get; set; } = 25f;
    public float BroadcastMaxSeconds { get; set; } = 30f;
    public bool AllowRoundLock { get; set; } = true;
}

/// <summary>
/// Lab participant covering admin commands that must queue owner-thread work:
/// heal a player, broadcast, and lock/unlock the round. Commands accept an
/// explicit player query so they can be exercised from the server console.
/// </summary>
public sealed class AdminTools : Plugin<AdminToolsConfig>
{
    private int heals;
    private int broadcasts;
    private int lockChanges;

    protected override void OnPluginEnabled()
    {
        Commands.RegisterAdmin("lab-admin-heal", AdminPermission.PlayersManagement, OnHeal);
        Commands.RegisterAdmin("lab-admin-broadcast", AdminPermission.Announcer, OnBroadcast);
        Commands.RegisterAdmin("lab-admin-round-lock", AdminPermission.RoundEvents, OnRoundLock);
        Log.Info("lab.admin-tools enabled");
    }

    protected override void OnPluginDisabled()
        => Log.Info($"lab.admin-tools disabled; heals={heals} broadcasts={broadcasts} lockChanges={lockChanges}");

    private string OnHeal(PluginCommandContext command)
    {
        if (command.Args.Count != 1 || string.IsNullOrWhiteSpace(command.Args[0]))
            return "usage: lab-admin-heal <player-query|all>";
        string query = command.Args[0];
        bool queued = TryPostToOwner(() =>
        {
            if (query.Equals("all", StringComparison.OrdinalIgnoreCase))
            {
                foreach (Player player in Player.List)
                {
                    if (player.IsAlive && player.TryHeal(Config.HealAmount))
                        heals++;
                }
                Log.Info($"lab.admin-tools healed all live players by {Config.HealAmount:0.#}");
                return;
            }

            if (!Player.TryGet(query, out Player target))
            {
                Log.Warn($"lab.admin-tools heal target '{query}' was not found.");
                return;
            }
            if (!target.IsAlive)
            {
                Log.Info($"lab.admin-tools heal skipped for '{query}': not alive.");
                return;
            }
            bool healed = target.TryHeal(Config.HealAmount);
            if (healed) heals++;
            Log.Info($"lab.admin-tools heal target='{query}' amount={Config.HealAmount:0.#} result={healed}");
        });
        return queued ? $"lab-admin-heal queued for '{query}'" : "lab-admin-heal queue rejected";
    }

    private string OnBroadcast(PluginCommandContext command)
    {
        if (command.Args.Count < 2)
            return "usage: lab-admin-broadcast <seconds> <text...>";
        if (!float.TryParse(command.Args[0], NumberStyles.Float, CultureInfo.InvariantCulture, out float seconds)
            || seconds <= 0f || seconds > Config.BroadcastMaxSeconds || float.IsNaN(seconds))
            return $"seconds must be between 0 and {Config.BroadcastMaxSeconds:0.#}";
        string text = string.Join(' ', command.Args.Skip(1));
        if (text.Length > 250)
            return "broadcast text too long (max 250 characters)";

        bool queued = TryPostToOwner(() =>
        {
            bool sent = Server.TryBroadcast(text, seconds);
            if (sent) broadcasts++;
            Log.Info($"lab.admin-tools broadcast sent={sent} seconds={seconds:0.#} text='{text}'");
        });
        return queued ? "lab-admin-broadcast queued" : "lab-admin-broadcast queue rejected";
    }

    private string OnRoundLock(PluginCommandContext command)
    {
        if (!Config.AllowRoundLock)
            return "round lock is disabled by config";
        if (command.Args.Count != 1 || command.Args[0] is not ("on" or "off"))
            return "usage: lab-admin-round-lock on|off";
        bool locked = command.Args[0] == "on";
        bool queued = TryPostToOwner(() =>
        {
            bool ok = Round.TrySetLocked(locked);
            if (ok) lockChanges++;
            Log.Info($"lab.admin-tools round lock requested={locked} result={ok}");
        });
        return queued ? $"lab-admin-round-lock queued ({command.Args[0]})" : "lab-admin-round-lock queue rejected";
    }
}
