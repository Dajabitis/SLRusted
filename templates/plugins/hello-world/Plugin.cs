using SLForge.SDK.Plugin;

namespace {{ROOT_NAMESPACE}};

public sealed class {{ENTRY_TYPE}} : Plugin
{
    public override string Name => "{{PLUGIN_NAME}}";

    public override void OnEnabled()
    {
        Log.Info("Hello from {{PLUGIN_NAME}}!");

        // A simple immediate command: return a string to print it to the sender.
        Commands.RegisterPublic("slforge-sdk-hello", invocation =>
        {
            string target = invocation.Args.Count == 0 ? "world" : string.Join(" ", invocation.Args);
            return $"Hello, {target}!";
        });
    }

    public override void OnDisabled() => Log.Info("Goodbye from {{PLUGIN_NAME}}.");
}
