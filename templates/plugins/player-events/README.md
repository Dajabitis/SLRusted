# {{PLUGIN_NAME}} (Player Events template)

This READY template subscribes to three current player event channels:

- `Events.Player.Joined` - delivers a live `Player` at the next safe owner phase. The example logs the nickname and broadcasts a welcome.
- `Events.Player.Died` - informational; the example logs the recorded damage kind and value.
- `Events.Player.RoleChanged` - informational; the example logs the previous and new role.

## Files

- `plugin.json` - API 2 manifest (`entryType` = `{{ROOT_NAMESPACE}}.{{ENTRY_TYPE}}`).
- `Plugin.csproj` - .NET 10 project referencing `{{SDK_PROJECT}}`.
- `Plugin.cs` - the three subscriptions.
- `README.md` - this file.

## Important behavior

- Register at `OnEnabled`. Subscriptions belong to the plugin generation and are removed automatically on unload or reload.
- `Joined` is deferred to a safe owner phase; it may be skipped if the captured identity disconnects, changes, or the plugin unloads before delivery.
- `Died` and `RoleChanged` are informational notifications, not decisions. For a decision with staged mutation and cancellation use the matching pre-event, such as `Events.Player.Hurting` or `Events.Player.ChangingRole`.
- Callbacks run on the owner thread. Avoid blocking work there; queue longer work with the SDK's owner-work helpers.

## Placeholders and limits

Tokens: `{{PLUGIN_ID}}`, `{{PLUGIN_NAME}}`, `{{ROOT_NAMESPACE}}`, `{{ENTRY_TYPE}}`, `{{SDK_PROJECT}}`.
No build, package or runtime test is performed by the template tooling.
