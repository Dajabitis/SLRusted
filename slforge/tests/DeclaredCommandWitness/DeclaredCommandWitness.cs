using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

/// <summary>For installed_declared_commands_use_the_live_game_and_reply_at_once.</summary>
public sealed class DeclaredCommandWitness : Plugin
{
    public override void OnEnabled() { }

    [Command("account", Permission = nameof(AdminPermission.PlayersManagement))]
    string Account(Player player) => player.UserId ?? "none";

    [Command("wound", Permission = nameof(AdminPermission.PlayersManagement))]
    string Wound(IReadOnlyList<Player> players, float health)
    {
        foreach (var player in players) player.SetHealth(health);
        return $"{players.Count} {players[0].Health}";
    }

    [Command("whoami", Everyone = true)]
    string WhoAmI(PluginCommandContext sender, [Sender] Player me) => $"{sender.SenderName} {me.ConnectionId}";
}
