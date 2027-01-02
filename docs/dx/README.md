# SLForge developer guides

These guides cover authoring, packaging and operating **managed C# plugins** for
the Greenfield SLForge host (`SLForge.SDK` 2.0.0, package API version 2).

> **Evidence boundary.** The guides were written by reading the SDK, host and
> examples in this checkout. No game, server or plugin runtime was started for
> this DX work, so nothing here is a runtime-acceptance claim. Status labels used
> below are **IMPLEMENTED** (present in source), **STATIC VERIFIED** (read and
> checked against source), **RUNTIME VERIFIED** and **ACCEPTED**. The runtime
> status of the plugin system is tracked outside these guides; do not infer it
> from the presence of this documentation.

## Guides

| Guide | Read it for |
|---|---|
| [Getting Started](Getting-Started.md) | A first API 2 plugin from template or hand-written project to an installed directory. |
| [Plugin Lifecycle](Plugin-Lifecycle.md) | Entry point, manifest-bound activation, enable/disable, reload and unload semantics. |
| [Events](Events.md) | Subscription API, priority and ordering, staged cancellation and the event catalogue. |
| [Commands](Commands.md) | Command registration, permissions, sender context and queued versus immediate handlers. |
| [Scheduling](Scheduling.md) | Owner-queue work with `RunOnce`, `RunEvery`, `TryPostToOwner` and `RunOnServerAsync`. |
| [Thread Safety](Thread-Safety.md) | The owner-thread contract, deferred work, cancellation and safe shutdown. |
| [Configuration](Configuration.md) | `Plugin<TConfig>`, `settings.jsonc`, defaults, load failures and explicit saving. |
| [Packaging](Packaging.md) | API 2 manifest, install layout, dependencies, shared assemblies and `.sfpkg` distribution. |
| [Migration from EXILED](Migration-EXILED.md) | Concept mapping, porting steps and gaps when moving an EXILED plugin. |
| [Migration from LabAPI](Migration-LabAPI.md) | The same for a LabAPI plugin. |
| [Offline Inspector](inspector/README.md) | Running the local inspector over synthetic event fixtures; usage, boundaries, report schema and CLI options. |

## Offline Inspector

The DX tooling includes a **local, offline** inspector over synthetic NDJSON
event fixtures. From the repository root:

```powershell
python -I tools/slforge-inspector/inspector.py --fixture-dir tools/slforge-inspector/fixtures --markdown -
```

`-` writes the Markdown report to stdout. The tool reads supplied fixture files
only; it does not connect to a running server, read live game state or promise
telemetry from a plugin host. See the [Inspector README](inspector/README.md) for
usage and boundaries, and the
[schema and CLI contract](inspector/SCHEMA.md) for options, report schema and
exit codes. Without `--strict`, input problems are listed but do not fail the
run; `--strict` exits with code `3` on input problems.

## The short version

- **Runtime and language.** Managed plugins are .NET 8 assemblies loaded in the
  server process. Rust plugins are statically linked and are not packaged or
  loaded through `plugin.json`. There is no dynamic Rust plugin ABI.
- **Manifest.** `plugin.json` has exactly the API 2 fields `id`,
  `entryAssembly`, `entryType`, `apiVersion`, `dependencies` and
  `sharedAssemblies`; `apiVersion` must be `2`. API 1 manifests are refused.
- **Install layout.** The entry assembly and `plugin.json` are direct siblings in
  the plugin directory. The host does not install or load an `.sfpkg` itself.
- **Callbacks.** Event handlers, commands and scheduled work use the plugin
  instance/generation API (`Events`, `Commands`, `RunOnce`, `RunEvery`) and run
  on the server owner thread. Do not block that thread.
- **Configuration.** `Plugin<TConfig>` loads a typed `settings.jsonc` from this
  plugin's scoped configuration directory before `OnPluginEnabled`; changes are
  written only by an explicit save.
- **Cleanup.** Unload cancels the lifetime and owner queue, and the host clears
  generation-owned subscriptions, commands and content. Still release your own
  resources in `OnDisabled` (or `OnUnregister` for `SLForgeModule`).

## What is not available

These are intentionally **not** promised by the guides:

- **Custom roles — PROPOSED.** The managed SDK has no custom-role registration
  or assignment extension point. Use roles, inventory, effects, commands and
  events that exist instead; do not plan a port around a custom-role template.
- **Direct `.sfpkg` installation — not implemented.** `.sfpkg` is a DX
  distribution artifact only. Extract the files into the documented directory
  layout before loading.
- **Dynamic Rust plugin ABI — not implemented.** Rust plugins remain statically
  linked and do not use `plugin.json`.
- **Telemetry and inspection — not a promise.** The DX inspector work is
  synthetic/offline unless a separate runtime connection is accepted; do not
  assume live game telemetry or a supported inspection protocol.
- **Cross-language config or dependency equivalence.** A managed `plugin.json`
  does not package or declare dependencies for a Rust module.

## Source of truth and related material

When a guide and the code disagree, the code and the host tests win.

- [SLForge plugin quickstart](../../slforge/README.md) — build, sidecar layout
  and operator commands.
- [SLForge SDK v10 notes](../SLFORGE-SDK-V10.md) and
  [current API notes](../SLFORGE-CURRENT.md).
- [Public capability ledger](../SLFORGE-PUBLIC-CAPABILITIES.md) — what has
  actually been verified for managed and Rust paths; contains the detailed
  EXILED/LabAPI comparison.
- [Event migration map](../slforge-event-migration.csv) and
  [current event state](../slforge-event-current.csv).
- [NextGen event contracts](../NEXTGEN-CONTRACTS.md) — the separate NextGen
  event/damage boundary. The helpers in `SLForge.Testing` target that boundary,
  not the managed plugin loader.

## Scope of the DX test helpers

The `SLForge.Testing` additions described in
[SLForge.Testing's README](../../slforge/nextgen/SLForge.Testing/README.md)
(`IndependentDamageFixtures`, `VirtualClockTimeline`, `HandlerRecorder<TArgs>`,
`PluginGenerationHarness`) are test-support code for the NextGen event and
scheduler boundary. They do not change the runtime, the managed SDK, or any
existing test. They are static-reviewed only and are **not built** in this
window.
