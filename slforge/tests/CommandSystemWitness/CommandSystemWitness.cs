using CommandSystem;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

/// <summary>For installed_command_classes_use_the_live_game_and_reply_at_once.</summary>
public sealed class CommandSystemWitness : Plugin
{
    public override void OnEnabled() { }
}

[CommandHandler(typeof(RemoteAdminCommandHandler))]
public class AccountCommand : ICommand, IUsageProvider
{
    public string Command => "account";
    public string[] Aliases => ["acc"];
    public string[] Usage => ["%player%"];
    public string Description => "Shows a player's user ID";

    public bool Execute(ArraySegment<string> arguments, ICommandSender sender, out string response)
    {
        bool found = Player.TryGet(arguments.At(0), out var player);
        response = found ? player.UserId ?? "none" : "no player";
        return found;
    }
}

[CommandHandler(typeof(RemoteAdminCommandHandler))]
public class WoundCommand : ICommand
{
    public string Command => "wound";
    public string[] Aliases => [];
    public string Description => "Sets the sender's health";

    public bool Execute(ArraySegment<string> arguments, ICommandSender sender, out string response)
    {
        if (!sender.CheckPermission(PlayerPermissions.PlayersManagement, out response)) return false;
        if (!Player.TryGet(sender, out var player))
        {
            response = "not a player";
            return false;
        }
        player.SetHealth(float.Parse(arguments.At(0)));
        response = $"{sender.LogName} {player.Health}";
        return true;
    }
}

[CommandHandler(typeof(ClientCommandHandler))]
public class ClientCommand : ICommand
{
    public string Command => "client-only";
    public string[] Aliases => [];
    public string Description => "";
    public bool Execute(ArraySegment<string> arguments, ICommandSender sender, out string response)
    {
        response = "client";
        return true;
    }
}
