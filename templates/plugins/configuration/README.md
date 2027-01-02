# {{PLUGIN_NAME}} (Configuration template)

This READY template derives from the real `Plugin<PluginSettings>` base. It loads
`settings.jsonc` when the host provides a configuration directory, greets joining
players, and saves a new greeting from an admin command.

## Settings

```json
{
  "GreetingEnabled": true,
  "WelcomeMessage": "Welcome to the server!"
}
```

The SDK creates this file with default values on first use and loads it before
`OnPluginEnabled` runs. A missing configuration directory or an unreadable file
falls back to defaults and logs an error. Property names in `settings.jsonc` match
the C# property names exactly.

## Commands

- `set-greeting <message>` - queued admin command requiring `AdminPermission.Broadcasting`. It updates the in-memory config and calls `SaveConfig()` on the owner queue. The command reply only confirms the work was queued; success or failure is logged.
- `greeting` - public immediate command that prints the current greeting setting (not a live player's state).

## Files

- `plugin.json` - API 2 manifest (`entryType` = `{{ROOT_NAMESPACE}}.{{ENTRY_TYPE}}`).
- `Plugin.csproj` - .NET 10 project referencing `{{SDK_PROJECT}}`.
- `Plugin.cs` - config model, loading, join greeting and save command.
- `README.md` - this file.

## Limits

Tokens: `{{PLUGIN_ID}}`, `{{PLUGIN_NAME}}`, `{{ROOT_NAMESPACE}}`, `{{ENTRY_TYPE}}`, `{{SDK_PROJECT}}`.
No build, package or runtime test is performed by the template tooling. Saving
synchronously on the owner queue is fine for a small file; avoid long I/O in
owner callbacks in production plugins.
