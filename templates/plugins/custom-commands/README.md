# {{PLUGIN_NAME}} (Custom Commands template)

This READY template registers two plugin commands with the current SDK:

- `echo <text>` - a public immediate command that returns the joined arguments. Use `Commands.RegisterPublic` to make ungated access explicit.
- `announce <message>` with alias `say` - an admin command gated by `AdminPermission.Broadcasting`. It queues a broadcast to every player currently in `Player.List` and returns "Announcement queued." only to confirm admission.

## Files

- `plugin.json` - API 2 manifest (`entryType` = `{{ROOT_NAMESPACE}}.{{ENTRY_TYPE}}`).
- `Plugin.csproj` - .NET 10 project referencing `{{SDK_PROJECT}}`.
- `Plugin.cs` - command registration and the queued broadcast.
- `README.md` - this file.

## Important behavior

- Immediate commands cannot use live gameplay APIs. The admin example uses `TryPostToOwner`; the queued callback runs on the owner queue and may then read `Player.List` and call `Broadcast`.
- `TryPostToOwner` returns false when the generation is stopping or the queue is full. The command reports that case instead of claiming delivery.
- Command names are unique server-wide: the first loaded plugin claiming a name wins. Removing this plugin's registrations is automatic on unload; the returned `IDisposable` tokens could unregister earlier.
- Admin permission checks happen before dispatch for every command surface.

## Placeholders and limits

Tokens: `{{PLUGIN_ID}}`, `{{PLUGIN_NAME}}`, `{{ROOT_NAMESPACE}}`, `{{ENTRY_TYPE}}`, `{{SDK_PROJECT}}`.
No build, package or runtime test is performed by the template tooling.
