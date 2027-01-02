# Configuration

> **Evidence.** IMPLEMENTED behaviour read from
> [`Plugin.cs`](../../slforge/SLForge.SDK/Plugin/Plugin.cs). Load/save failure
> handling and atomic writes are STATIC VERIFIED, not RUNTIME VERIFIED.

Managed plugins use a typed configuration in JSONC, which is JSON with comments, via `Plugin<TConfig>`. The host
provides a per-plugin configuration directory; `settings.jsonc` lives directly in
it and is scoped to the server instance and plugin directory. The host assigns
the directory at activation; the SDK
[`Plugin.cs`](../../slforge/SLForge.SDK/Plugin/Plugin.cs) uses
`ConfigurationDirectory` and never derives a path itself.

## Typed configuration

```csharp
using System.ComponentModel;
using SLForge.SDK.Plugin;

public sealed class HelloConfig
{
    [Description("Said to everybody who joins")]
    public string Greeting { get; set; } = "Hello";
    public int IntervalSeconds { get; set; } = 30;
}

public sealed class HelloPlugin : Plugin<HelloConfig>
{
    protected override void OnPluginEnabled()
    {
        Log.Info(Config.Greeting);
    }
}
```

- `TConfig` must be a class with a public parameterless constructor.
- `OnEnabled` is sealed on `Plugin<TConfig>`: it loads `Config`, then calls your
  `OnPluginEnabled`. Do not override `OnEnabled`.
- `Config` is a public property holding the loaded instance. It is replaced only
  at activation.
- A `[Description]` becomes a comment above the property in the file. Comments and a comma after the last
  property are fine when the file is read.
- The SDK saves and loads with `System.Text.Json`. Property names use
  the default serializer naming; use the standard `System.Text.Json` attributes
  (for example `[JsonPropertyName]`) if you need different names. There is no
  custom converter pipeline in `Plugin<TConfig>`.

## Load behaviour

`LoadOrCreateConfig(new TConfig())`:

1. If `settings.jsonc` does not exist but a `settings.json` from before does, takes it
   over and keeps the old file as `settings.json.old`. If neither exists, writes the supplied defaults using the
   SDK's indented JSON writer. (It does **not** pre-create an empty file.)
2. Reads and deserializes the file.
3. If reading or deserialization fails, or the deserialized value is `null`, the
   typed loader logs
   `Failed to load configuration, using defaults: <message>` and uses a fresh
   `TConfig` with property initializers.
4. An existing invalid file is not repaired during load. It remains on disk until
   you call `SaveConfig()` (or fix it by hand).

A null `ConfigurationDirectory` makes `Plugin<TConfig>` silently use a fresh
`TConfig`. If the path is non-null but the directory does not exist yet, it is
created when defaults are written; no error is logged. The typed loader logs and
falls back to defaults only when reading, creating, writing or deserializing
fails. `LoadOrCreateConfig` in your own code throws on those failures (and on a
missing configuration directory); only the typed loader converts errors into
defaults.

Defaults are written to disk only for a **missing** file. When an existing file
omits a member, System.Text.Json constructs `TConfig` (running its parameterless
constructor and property initializers) and leaves the omitted member at that
initialized value; it does not reset the member to a type default. An explicit
JSON `null` overwrites the initializer value. Add `required` members or explicit
nullable handling if absence must be detected.

## Saving

`SaveConfig()` serializes the current `Config` and writes `settings.jsonc`. It is
explicit — the SDK does not watch the file or auto-save your changes. Comments that
somebody has added to the file are lost; those from `[Description]` are written again.

- Writing creates the directory if needed and replaces the file via a temporary
  file in the same directory and a rename, so readers see either the old or the
  new complete file, not a partial write.
- `SaveConfig()` is not synchronized with other callers. Change `Config` and save
  on the owner thread; do not concurrently mutate it from a worker thread.
- The save writes the current `Config` object; a failed write surfaces as an
  exception from `SaveConfig`. Validate values before saving.

```csharp
Config.IntervalSeconds = 60;
SaveConfig();
```

## Reloading

The host does not hot-reload `settings.jsonc`. To apply an edited file, reload the
plugin (a new generation with a new instance, which reads the file at
activation). State not persisted by your plugin is lost.

## Directories

- `ConfigurationDirectory` — where `settings.jsonc` lives. Use this for
  configuration.
- `DataDirectory` — separate per-plugin data location for your own persisted
  state. Use it rather than deriving paths from the assembly location or the
  current working directory.
- Both are assigned by the host before `OnEnabled`. They can be null when a host
  does not provide storage; handle that where your plugin requires persistence.

`Paths` has the folders that are not one plugin's own, for a plugin that manages others:

| Path | Folder |
|---|---|
| `Paths.SLForge` | `SLForge`, with everything below |
| `Paths.Plugins` | `SLForge/plugins`, with `global` and a folder for each port |
| `Paths.Configs` | `SLForge/configs/<port>` |
| `Paths.Data` | `SLForge/data/<port>` |

If the owner has set `plugins` in `slforge.toml`, `Paths.Plugins` is that folder. Without a
host that provides folders, each throws `InvalidOperationException`.

The exact absolute path is host-defined (and varies with the server's storage
root and instance). Log or inspect the host's plugin information when you need
the concrete path; do not hard-code it in a plugin.

## Suggested shape

- Keep `Config` immutable in practice: load once, save explicitly when the operator
  changes something.
- Prefer small, JSON-friendly types (primitives, strings, lists, nested classes)
  over live game objects.
- Validate on use; deserialization accepts JSON the model can represent even when
  the value is not meaningful for your plugin.
- Never store secrets in shipped defaults; configuration lives on the server's
  disk and may be shared in support bundles.

## Related

- [Plugin Lifecycle](Plugin-Lifecycle.md) — when config is loaded and how reload
  interacts with retirement.
- [Thread Safety](Thread-Safety.md) — mutate/save on the owner thread.
- [Scheduling](Scheduling.md) — use config values to schedule work after enable.
