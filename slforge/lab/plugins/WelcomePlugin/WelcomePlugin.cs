using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

namespace SLForge.Lab.Welcome;

/// <summary>Typed configuration, loaded from settings.json by Plugin&lt;TConfig&gt;.</summary>
public sealed class WelcomeConfig
{
    public string Message { get; set; } = "Welcome to the SLForge lab, {name}.";
    public float DurationSeconds { get; set; } = 5f;
    public bool AnnounceReconnect { get; set; } = false;
}

/// <summary>
/// Stage 6 lab participant: typed config, a join event, a public status command
/// and an admin command that persists configuration through SaveConfig().
/// </summary>
public sealed class WelcomePlugin : Plugin<WelcomeConfig>
{
    private int joins;
    private int broadcasts;

    protected override void OnPluginEnabled()
    {
        Events.Player.Joined(OnJoined);
        Commands.RegisterPublic("lab-welcome", OnStatus);
        Commands.RegisterAdmin("lab-welcome-set", AdminPermission.Announcer, OnSetMessage);
        Log.Info($"lab.welcome enabled; message='{Config.Message}' duration={Config.DurationSeconds:0.0}s");
    }

    protected override void OnPluginDisabled()
    {
        Log.Info($"lab.welcome disabled; joins={joins} broadcasts={broadcasts}");
    }

    private void OnJoined(PlayerJoinedEvent e)
    {
        joins++;
        string message = Config.Message.Replace("{name}", e.Player.Nickname, StringComparison.Ordinal);
        if (e.Player.TrySendBroadcast(message, Math.Max(1f, Config.DurationSeconds)))
            broadcasts++;
        Log.Debug($"lab.welcome greeted {e.Player.Nickname}");
    }

    private string OnStatus(PluginCommandContext context)
        => $"lab.welcome version=1 joins={joins} broadcasts={broadcasts} message='{Config.Message}'";

    private string OnSetMessage(PluginCommandContext context)
    {
        if (context.Args.Count != 1 || string.IsNullOrWhiteSpace(context.Args[0]))
            return "usage: lab-welcome-set <single-token-message>";
        string message = context.Args[0];
        if (message.Length > 200)
            return "message too long (max 200 characters)";
        Config.Message = message;
        SaveConfig();
        return "lab-welcome-set saved";
    }
}
