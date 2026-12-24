# {{PLUGIN_NAME}} (Damage Modifier template)

This READY template subscribes to `Events.Player.Hurting`, the real
`BeforeDamageEvent` decision delivered after server-side protection and before
damage is applied. It halves ordinary positive damage.

## Behavior

- `ev.IsInstantKill` (the host's `-1` sentinel) and non-positive values are left unchanged.
- Ordinary positive damage is multiplied by `0.5` on the staged event args.
- The handler never cancels damage and never re-enters the game API; it only uses the copied snapshot on the event.
- `priority: 10` runs this handler before lower-priority subscribers and before ties that registered later.

## Files

- `plugin.json` - API 2 manifest (`entryType` = `{{ROOT_NAMESPACE}}.{{ENTRY_TYPE}}`).
- `Plugin.csproj` - .NET 10 project referencing `{{SDK_PROJECT}}`.
- `Plugin.cs` - the BeforeDamage subscription.
- `README.md` - this file.

## Decision semantics

- Handlers for one plugin share staged args in priority order. If a handler throws, the host rolls back that handler's partial mutations, including a cancellation.
- Accepted cancellation is sticky across handlers and plugins. This template does not call `Cancel()`; adding it would be a separate policy decision.
- `SetDamage` replacements are validated ordinary damage; the host's `-1` sentinel must remain intact when present. The template's guard preserves it.
- Cancellations and failures do not produce a completed damage event.

## Placeholders and limits

Tokens: `{{PLUGIN_ID}}`, `{{PLUGIN_NAME}}`, `{{ROOT_NAMESPACE}}`, `{{ENTRY_TYPE}}`, `{{SDK_PROJECT}}`.
No build, package or runtime test is performed by the template tooling.
