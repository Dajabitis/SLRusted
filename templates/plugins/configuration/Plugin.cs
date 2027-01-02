using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

namespace {{ROOT_NAMESPACE}};

/// <summary>Serialized to settings.jsonc when a configuration directory is available.</summary>
public sealed class PluginSettings
{
    public bool GreetingEnabled { get; set; } = true;
    public string WelcomeMessage { get; set; } = "Welcome to the server!";
}

public sealed class {{ENTRY_TYPE}} : Plugin<PluginSettings>
{
    public override string Name => "{{PLUGIN_NAME}}";

    protected override void OnPluginEnabled()
    {
        Log.Info(ConfigurationDirectory is null
            ? "No configuration directory; using in-memory defaults."
            : $"Configuration directory: {ConfigurationDirectory}");

        Events.Player.Joined(ev =>
        {
            if (Config.GreetingEnabled)
                ev.Player.Broadcast(Config.WelcomeMessage);
        });

        // Queued admin command: allow the owner to update and persist the
        // settings without blocking an immediate command handler.
        Commands.RegisterQueuedAdmin("set-greeting", AdminPermission.Broadcasting, invocation =>
        {
            string message = string.Join(" ", invocation.Args).Trim();
            if (message.Length == 0)
            {
                Log.Warn("set-greeting requires a non-empty message.");
                return;
            }

            Config.WelcomeMessage = message;
            Config.GreetingEnabled = true;
            SaveConfig();
            Log.Info("Greeting saved to settings.jsonc.");
        });

        Commands.RegisterPublic("greeting", _ =>
            Config.GreetingEnabled ? $"Current greeting: {Config.WelcomeMessage}" : "Greeting is disabled.");
    }
}
