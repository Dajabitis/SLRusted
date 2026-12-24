# {{PLUGIN_NAME}} (Scheduler template)

This READY template shows both SDK scheduling forms:

- `RunOnce(TimeSpan.FromSeconds(5), ...)` - queues one owner-thread callback after the delay.
- `RunEvery(TimeSpan.FromSeconds(30), ...)` - queues a recurring owner-thread callback and does not start the next delay until the previous callback returns.

Both callbacks log or read live state (`Player.List`) only while on the owner queue.

## Files

- `plugin.json` - API 2 manifest (`entryType` = `{{ROOT_NAMESPACE}}.{{ENTRY_TYPE}}`).
- `Plugin.csproj` - .NET 10 project referencing `{{SDK_PROJECT}}`.
- `Plugin.cs` - the two scheduled tasks and explicit disposal.
- `README.md` - this file.

## Lifecycle behavior

- `RunOnce` and `RunEvery` return `IDisposable` tokens. The example keeps them and disposes both in `OnDisabled`.
- Unloading or reloading also cancels pending work through the plugin lifetime. A callback that has already begun may finish.
- Work is deferred to the owner queue; do not block that queue with long synchronous operations.

## Placeholders and limits

Tokens: `{{PLUGIN_ID}}`, `{{PLUGIN_NAME}}`, `{{ROOT_NAMESPACE}}`, `{{ENTRY_TYPE}}`, `{{SDK_PROJECT}}`.
No build, package or runtime test is performed by the template tooling.
