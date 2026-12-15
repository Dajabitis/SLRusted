using System.IO;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

/// A shift supervisor can post a notice without granting console access.
public sealed class AdminCommands : Plugin
{
    public override void OnEnabled()
    {
        Commands.RegisterAdmin("rp-notice", AdminPermission.Broadcasting, Notice, "rp-msg");
        // No target argument: only the current sender can see their own duty status.
        Commands.Register("rp-status", command =>
        {
            if (command.Args.Count != 0) return "Usage: rp-status";
            return TryPostForSender(command, player =>
            {
                player.Broadcast(player.IsAlive ? "On duty." : "Off duty.", 5);
                // Integration receipt, written only on successful owner delivery.
                Directory.CreateDirectory(DataDirectory!);
                File.AppendAllText(Path.Combine(DataDirectory!, "status.txt"), "sent\n");
            }) ? "Status queued." : "Status not queued.";
        });
    }

    string Notice(PluginCommandContext command)
    {
        var message = string.Join(" ", command.Args).Trim();
        if (message.Length == 0) return "Usage: rp-notice <message>";
        if (message.Length > 256 || message.Contains('\0')) return "Invalid notice (maximum 256 characters).";

        // Command dispatch has no live world access; success here means admission, not delivery.
        return TryPostToOwner(() =>
        {
            Server.Broadcast(message, 5);
            // Acceptance receipt only, after the server accepted the broadcast.
            Directory.CreateDirectory(DataDirectory!);
            File.WriteAllText(Path.Combine(DataDirectory!, "notice.txt"), message);
        }) ? "Notice queued." : "Notice not queued.";
    }

    public override void OnDisabled() { }
}
