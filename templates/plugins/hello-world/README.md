# {{PLUGIN_NAME}} (Hello World template)

This READY template creates a minimal SLForge plugin. It uses only the current
`SLForge.SDK.Plugin` API.

## Files

- `plugin.json` - API 2 manifest. `entryType` is `{{ROOT_NAMESPACE}}.{{ENTRY_TYPE}}`; `entryAssembly` is `{{ENTRY_TYPE}}.dll`.
- `Plugin.csproj` - .NET 10 project with an SDK `ProjectReference` supplied by `{{SDK_PROJECT}}`.
- `Plugin.cs` - the plugin class. It logs on enable/disable and registers a public `slforge-sdk-hello` command.
- `README.md` - this file.

## Behavior

- On enable, the plugin logs `Hello from {{PLUGIN_NAME}}!`.
- `slforge-sdk-hello` on a console surface replies `Hello, world!`. Text after the command is joined into the greeting. The built-in `hello` command is not overridden. If installing multiple copies of the example, use a distinct command name for each plugin.
- The command is registered with `Commands.RegisterPublic`, so every command surface may invoke it.
- The SDK owns command cleanup and subscriptions when the plugin unloads.

## Placeholders

`{{PLUGIN_ID}}`, `{{PLUGIN_NAME}}`, `{{ROOT_NAMESPACE}}`, `{{ENTRY_TYPE}}`, and `{{SDK_PROJECT}}`.
`ENTRY_TYPE` must be a valid C# class identifier. The class is declared in namespace `{{ROOT_NAMESPACE}}`.

## Limits

- No build, package or runtime test is performed by the template tooling.
- The plugin does not read or write configuration, game state, or custom content.
