using SLForge.SDK.Plugin;

namespace {{ROOT_NAMESPACE}};

/// <summary>Public contract for the service this module registers.</summary>
public interface IExampleGreetingService
{
    string Greet(string name);
}

/// <summary>
/// A module registers services in OnRegister. The host clears its registrations
/// when this generation unloads or reloads.
/// </summary>
public sealed class {{ENTRY_TYPE}} : SLForgeModule
{
    public override string Name => "{{PLUGIN_NAME}}";

    public override void OnRegister(IModuleContext context)
    {
        context.Services.Register<IExampleGreetingService>(new ExampleGreetingService());
        Log.Info("Example greeting service registered.");
    }

    public override void OnUnregister()
    {
        // No unregister call is needed: service registrations are scoped to
        // this generation and removed by the host during teardown.
        Log.Info("Example greeting service retired.");
    }
}

public sealed class ExampleGreetingService : IExampleGreetingService
{
    public string Greet(string name) => $"Hello, {name}!";
}
