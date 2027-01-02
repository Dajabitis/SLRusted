# Migrating a plugin from EXILED

> **Evidence.** The SLForge side of this mapping is IMPLEMENTED and source-read
> (see [Events](Events.md), [Commands](Commands.md),
> [Plugin Lifecycle](Plugin-Lifecycle.md)). EXILED is a different framework with
> its own versions and semantics: EXILED names here are orientation only. There
> is **no shipped EXILED compatibility layer, attribute adapter or automatic
> converter**, and this migration path has not been executed end-to-end.

A port is a rewrite of the integration points, not an assembly rename. Keep the
gameplay logic; replace the framework plumbing. Budget time for the gaps listed
below, especially Harmony patches, coroutines and anything that needs a
pre-commit veto the SLForge event surface does not offer.

## Concept map

| EXILED concept (orientation) | SLForge target | Notes |
|---|---|---|
| `[Plugin]`-style metadata / plugin class | `plugin.json` (API 2) + `Plugin` or `Plugin<TConfig>` | Entry type, assembly and ID live in the manifest. See [Packaging](Packaging.md). |
| `Config` (YAML) | `Plugin<TConfig>.Config` (`settings.yml`) | YAML here too, with `snake_case` names. Defaults for omitted members come from property initializers (an explicit `null` overwrites); comments are lost. |
| Static event handlers (`Exiled.Events.Handlers.*`) | Instance `Events.Player/Server/Inventory/Firearm/Facility/Scp/Communication/Effect.*` | Register in `OnEnabled`/`OnPluginEnabled`; do not use a static event. Subscriptions die with the generation. |
| Handler `priority` / event priorities | `priority` argument on each subscription | Higher first; ties keep registration order. |
| `IsAllowed = false` / cancel | `Cancel()` / `IsAllowed = false` on pre-events | Staged and sticky per plugin; a later handler cannot un-cancel. |
| `Player.Hurting` (`DamageHandler`, `IsAllowed`) | `Events.Player.Hurting(BeforeDamageEvent)` | Use `Damage`/`SetDamage`; preserve the `-1` instant-kill sentinel. God Mode short-circuits before `Hurting`. |
| `Player.ChangedRole` / role-change hooks | `Events.Player.ChangingRole` (pre) and `RoleChanged` (post) | `ChangingRole` is staged/cancellable and re-validates role/spawn flags. `-1` spawn flags are preserved; do not write arbitrary flags. |
| `Player.Died` | `Events.Player.Died` | Post-damage-pipeline, informational. |
| Player joined/ready | `Events.Player.Joined` | Deferred to the next safe owner phase with an incarnation recheck; may be skipped if the player left/changed role before delivery. |
| Player left | `Events.Player.Leaving` | Pre-removal observation; no veto. |
| Player lookup (`Player.Get`, lists) | `Player.Get(int)`, `Player.Find(text)`, `Player.TryGet`, `Player.List` (SDK features) | `Get(int)` is a Remote Admin player ID, not a user ID; `Find` is not `LabAPI.Get(userId)`. Snapshots and resolution rules differ. |
| `player.Broadcast(duration, message)` | `player.Broadcast(message, seconds)` | Argument order is reversed relative to EXILED; verify the exact overload in your SDK revision. |
| Commands (`[Command]`, RA classes) | `Commands.RegisterAdmin` / `RegisterPublic` / queued variants | Explicit registration, no attribute scanning. Names ≤ 64 chars, built-ins win, first loaded plugin wins. |
| Coroutines / `async void` event work | `RunOnce`, `RunEvery`, `RunOnServerAsync`, `TryPostToOwner` | Owner-thread work with a lifetime. No coroutine scheduler. |
| Harmony patches / IL transpilers | No equivalent | Replace with a supported event/policy; if the hook does not exist, the feature cannot be ported one-to-one. |
| Reflection into private game internals, fake syncvars | Not part of the SDK | Not supported. Rebuild on documented SDK APIs or drop the feature. |
| Custom roles (if you use any) | **Not available (PROPOSED)** | The SDK has no custom-role registration/assignment extension point. |
| Custom items/effects (if used) | `CustomItems` / `CustomEffects` surfaces in the SDK | See the `custom-items` template and the SDK; migrate registration explicitly. |

The historical comparison tables and per-event notes live in
[`docs/SLFORGE.md`](../SLFORGE.md),
[`docs/SLFORGE-PUBLIC-CAPABILITIES.md`](../SLFORGE-PUBLIC-CAPABILITIES.md) and
the event CSVs. They are the reference for choosing events; the guides here
describe the current plugin-facing API.

## Port in this order

1. **Inventory features.** List every EXILED hook, Harmony patch, config key,
   command and permission. For each, decide: supported event/API, redesign, or
   drop. Do not start with a stub that assumes parity.
2. **Create the API 2 project.** Use `python -I tools/slforge-cli/slforge.py new
   <id> --template hello-world` or copy an example. Move the entry class to
   `Plugin`/`Plugin<TConfig>`; create `plugin.json`. See
   [Getting Started](Getting-Started.md).
3. **Convert configuration** to a plain JSON-serializable `TConfig`. Map each
   EXILED setting by hand; validate values on use. See
   [Configuration](Configuration.md).
4. **Move event subscriptions one at a time.** Map to the closest typed event in
   the [catalogue](Events.md). Mark each hook as *observe*, *pre-commit
   mutate/cancel*, or *cannot be represented*. Prefer `ChangingRole` +
   `RoleChanged` and `Hurting` rather than trying to mutate shared state in a
   post-event.
5. **Replace command attributes** with explicit registration. Re-map permission
   names deliberately; SLForge `AdminPermission` values are not a drop-in copy of
   EXILED's permission enum. Use queued commands for gameplay actions.
6. **Replace coroutines and timers** with `RunOnce`/`RunEvery`, and move
   background results back with `TryPostToOwner`/`RunOnServerAsync`. See
   [Thread Safety](Thread-Safety.md).
7. **Delete Harmony/reflection workarounds** unless the same behaviour is
   expressible with a documented event or service. Do not carry a transpiler
   across.
8. **Clean up in `OnDisabled`** (or `OnUnregister` for `SLForgeModule`) for your
   own resources; do not rely on process exit as a cleanup callback.
9. **Validate and test on a disposable server.** `slforge validate` checks
   packaging only. Runtime behaviour still needs a real run with the matching
   server/SDK revision. The DX docs do not certify that run.

## Gaps and differences that bite

- **No Harmony equivalences.** An event that fires after an action cannot veto
  it. If the port depended on a prefix patch to allow/deny a vanilla action and
  SLForge exposes only a post-event, the feature needs a redesign or must be
  marked unsupported.
- **Staged decision semantics.** Changes are per-plugin and a throwing handler
  loses only its own changes. Cancellation is sticky. Logic that relied on
  "last handler wins" or on un-cancelling another plugin's veto must change.
- **Owner thread.** Long handlers, blocking waits, background access to game
  objects, or coroutines that resume off-thread do not work. Post results back.
- **Identity reuse.** Never carry a raw connection ID into delayed work. Use the
  captured incarnation identity and re-resolve inside the owner callback.
- **`Joined` timing.** `Events.Player.Joined` is deferred to a safe phase and can
  be skipped. Do not use it when you must observe the exact join moment; look for
  the channel that matches your need (`JoinedSnapshot`, `Added`).
- **Missing pre-events.** Examples of pre-vs-post differences in this area:
  handcuffing is observed as post `Handcuffed`/`HandcuffsRemoved`;
  escape/teleport are post notifications; there is no generic Harmony-style
  interception. Check the exact event kind before assuming a veto.
- **Custom roles are not an API.** `custom-roles` is a PROPOSED template for
  documenting the gap; do not use it as a role implementation.
- **Commands are explicit and globally competitive.** Built-in commands and
  earlier plugins win. Attributes that generated admin commands may need
  rethinking around a single command with subcommands.
- **No EXILED extensions/utilities.** EXILED's helper extension methods and
  wrappers for game objects are not present unless the SLForge SDK exposes the
  same feature. Re-implement against the actual SDK surface.
- **Rust is not a migration target for a managed plugin's ABI.** A Rust module is
  statically linked with its own registration API; it is not a way to keep a
  dynamic EXILED plugin binary.

## Verification checklist for the port

- [ ] `plugin.json` validates as API 2; `entryAssembly` and CLR `entryType`
      match the built assembly and class.
- [ ] No static `Exiled.*` references or Harmony dependencies remain.
- [ ] Every pre-event handler that vetoes uses a documented cancellable event.
- [ ] Commands have explicit permissions (admin) or are intentionally public.
- [ ] Config converts to JSON and survives a corrupt/missing file (defaults).
- [ ] Delayed/background work re-resolves identity and checks the lifetime.
- [ ] `OnDisabled` (or `OnUnregister` for `SLForgeModule`) releases plugin-owned
      resources.
- [ ] A real test run with the matching host/SDK records what was observed;
      packaging validation alone is not runtime evidence.

## Related

- [Migration from LabAPI](Migration-LabAPI.md) — same exercise for LabAPI.
- [Events](Events.md), [Commands](Commands.md), [Thread Safety](Thread-Safety.md).
- [Public capability ledger](../SLFORGE-PUBLIC-CAPABILITIES.md) for the verified
  capability matrix and per-event evidence.
