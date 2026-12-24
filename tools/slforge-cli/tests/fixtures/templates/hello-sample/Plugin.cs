using SLForge.SDK.Plugin;

namespace {{ROOT_NAMESPACE}};

public sealed class {{ENTRY_TYPE}} : Plugin
{
    public override string Name => "{{PLUGIN_NAME}}";

    public override void OnEnabled()
    {
        Log.Info("Fixture plugin {{PLUGIN_ID}} enabled.");
    }
}
