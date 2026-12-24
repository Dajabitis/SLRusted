# {{PLUGIN_NAME}} (Plugin Services template)

This READY template is an `SLForgeModule`. In `OnRegister` it registers
`IExampleGreetingService` through `IModuleContext.Services`. The service is
available to other managed plugins while this module generation is loaded.

## Provider code

```csharp
public interface IExampleGreetingService
{
    string Greet(string name);
}

public sealed class {{ENTRY_TYPE}} : SLForgeModule
{
    public override void OnRegister(IModuleContext context)
    {
        context.Services.Register<IExampleGreetingService>(new ExampleGreetingService());
    }
}
```

## Consumer shape

A separate plugin (not included here) resolves the service through its own
context after this provider has loaded:

```csharp
var greetings = Context.Services.Get<IExampleGreetingService>();
string text = greetings.Greet(player.Nickname);
```

The consumer needs a reference to the assembly that defines
`IExampleGreetingService`; a shared contracts assembly is the usual way to avoid
depending on the provider plugin's implementation assembly.

## Important behavior

- `SLForgeModule` seals `OnEnabled`/`OnDisabled` and calls `OnRegister`/`OnUnregister`; do not override those lifecycle methods.
- Services are generation-scoped. They disappear when this module unloads or reloads, and consumers must not cache them across a reload.
- Register each service contract once, and resolve it only after the provider has loaded.
- This is a managed in-process service. The optional ABI service marker and native dispatch are separate features and are not needed for this template.

## Files

- `plugin.json` - API 2 manifest (`entryType` = `{{ROOT_NAMESPACE}}.{{ENTRY_TYPE}}`).
- `Plugin.csproj` - .NET 10 project referencing `{{SDK_PROJECT}}`.
- `Plugin.cs` - interface, module and implementation.
- `README.md` - this file.

## Placeholders and limits

Tokens: `{{PLUGIN_ID}}`, `{{PLUGIN_NAME}}`, `{{ROOT_NAMESPACE}}`, `{{ENTRY_TYPE}}`, `{{SDK_PROJECT}}`.
No build, package or runtime test is performed by the template tooling.
