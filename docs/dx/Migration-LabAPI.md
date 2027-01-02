# Migrating a plugin from LabAPI

> **Evidence.** The SLForge target is IMPLEMENTED and source-read (see
> [Events](Events.md), [Commands](Commands.md),
> [Plugin Lifecycle](Plugin-Lifecycle.md)). LabAPI names are orientation only —
> the framework has its own versions and wrappers. **The bridge in
> `slforge/labapi` runs only simple LabAPI plugins as they are**, with few Harmony patches. This migration has not been run
> end-to-end by the DX work.

LabAPI plugins typically lean on static event handlers, framework wrappers and
reflection/automatic registration. SLForge replaces those with an explicit,
instance-owned API: a manifest entry point, `Events.*` subscriptions, explicit
command registration, and an owner-thread scheduling model. Plan a port that
keeps gameplay logic and replaces the integration plumbing.

## Concept map

| LabAPI concept (orientation) | SLForge target | Notes |
|---|---|---|
| Plugin class auto-discovered by the framework | `plugin.json` (API 2) + `Plugin` or `Plugin<TConfig>` | Explicit entry assembly, CLR entry type and unique ID. See [Packaging](Packaging.md). |
| Framework API-version requirement | `apiVersion: 2` host contract | The manifest gates the managed API version. There is no per-plugin minimum host-version field; match the server/SDK revision at deployment. |
| YAML configuration with comments | `settings.jsonc` via `Plugin<TConfig>` | Manual YAML → JSONC conversion; `[Description]` becomes a comment here too. System.Text.Json rules apply. |
| Static event handlers | Instance `Events.Player/Server/Inventory/Firearm/Facility/Scp/Communication/Effect.*` | Subscribe in enable; all subscriptions belong to the generation and disappear at unload. |
| Event handler priority | `priority` parameter per subscription | Higher first; ties keep registration order. |
| `IsAllowed = false` / cancel | `Cancel()` / `IsAllowed = false` on pre-events | Staged and sticky. A later handler cannot undo another handler's cancel. |
| Damage pre-event | `Events.Player.Hurting(BeforeDamageEvent)` | Mutate `Damage`; preserve `-1`; God Mode short-circuits before the event. |
| Role change | `ChangingRole` (pre) + `RoleChanged` (post) | Pre-event validates role/spawn-flag values; exclude the death-to-Spectator path if you relied on receiving every transition. |
| Join/ready | `Events.Player.Joined` | Delivered at the next safe owner phase with an incarnation check; may be skipped. `JoinedSnapshot` is the direct ready channel with copied values. |
| Player lookup by user ID | `Player.Get(int)` / `Player.Find(text)` / `Player.TryGet` | Not `LabAPI.Get(userId)`: SLForge `Get(int)` is a Remote Admin player ID, and `Find` has its own unique-match rules. Rewrite lookups against the SLForge identity APIs. |
| Broadcast call | `Broadcast(message, seconds)` | Verify the SDK overload; the argument order follows the SDK, not the framework you are leaving. |
| Command classes / auto-registration | `Commands.RegisterAdmin` / `RegisterQueuedAdmin` / `RegisterPublic` / `RegisterPublicQueued` | Registration is explicit; built-in names win, first loaded plugin wins, names ≤ 64 chars. There is no command-attribute scan. |
| Coroutines, `async void`, `Task.Run` touching game state | `RunOnce`, `RunEvery`, `TryPostToOwner`, `RunOnServerAsync` | Owner-thread callbacks; no coroutine scheduler. |
| Harmony / IL patches | No equivalent | Re-express with supported events/policies or drop. Some hooks are pre-events here; some are only post-events. |
| Reflection into private internals or wrappers | SDK APIs only | LabAPI wrappers are not present; rebuild against actual SLForge APIs. |
| Custom roles (if you use any) | **Not available (PROPOSED)** | No custom-role registration/assignment API exists. |
| Custom items/effects | SDK `CustomItems` / `CustomEffects` surfaces | Register explicitly; see the `custom-items` template. |

The reference tables for choosing events and recording capability gaps are
[`docs/SLFORGE.md`](../SLFORGE.md),
[`docs/SLFORGE-PUBLIC-CAPABILITIES.md`](../SLFORGE-PUBLIC-CAPABILITIES.md) and
the event CSVs. They supersede any guess here about an individual event.

## Port in this order

1. **Inventory** every LabAPI hook, wrapper call, config key, command and
   dependency. Classify each as supported, needs redesign, or unsupported.
2. **Create the API 2 project** with the CLI or from an example. Write
   `plugin.json`, name the entry assembly/type correctly, and derive from
   `Plugin`/`Plugin<TConfig>`. See [Getting Started](Getting-Started.md).
3. **Convert configuration** to plain JSON types. Re-express validation in code;
   document any setting whose semantics no longer match.
4. **Move event handlers individually** to the closest SLForge event. Decide for
   each whether it is observation, pre-commit mutation or cancellation. Where
   only a post-event exists, do not assume a veto works.
5. **Replace the command layer** with explicit registrations and explicit
   permissions. LabAPI's `HasPermissions("a.b")` becomes `HasPermission("a.b")` with
   the same names, given with the [`perm` command](../PERMISSIONS.md); custom permissions are accepted only by the
   string-permission `Register` family (not the queued family).
6. **Replace background/coroutine work** with owner work and posted results.
   Re-resolve identity; never carry a live `Player` across threads.
7. **Remove wrappers and reflection** that have no SDK equivalent, or mark the
   feature unsupported.
8. **Handle reload.** There is no separate "reloaded" hook: reload creates a new
   generation and instance, retires the old one and re-reads configuration.
9. **Validate and test** on a disposable server. CLI validation is static only;
   runtime evidence requires a real run.

## Gaps and differences that bite

- **No wrappers layer.** LabAPI's convenience wrappers and extension methods are
  not a compatibility promise. Port each call to a documented SDK member; where
  none exists, that feature is a gap.
- **Player lookup semantics.** `LabAPI.Get(userId)` has no direct replacement.
  `Player.Get(int)` takes a Remote Admin player ID; `Player.Find(text)` resolves
  names uniquely and can return `null`. Choose and test the right lookup.
- **Framework/API version gating.** The managed contract is versioned by
  `apiVersion: 2`, not by a per-plugin framework version field. A plugin built
  against a different host/SDK revision may load but misbehave; match revisions
  and treat that as a deployment requirement.
- **Commands.** Auto-registered command classes do not carry over. Command names
  can collide with built-ins or plugins loaded earlier, and command names are
  globally visible across surfaces. Aliases are explicit. Permission names must
  be mapped.
- **Pre-commit coverage is not universal.** Only some events are staged
  decisions. For example, handcuffing, teleport and escape are observed as
  post-events in SLForge, so a port that relied on vetoing them has no direct
  equivalent. Check the event kind before promising the same control.
- **Joined timing and skipped callbacks.** `Events.Player.Joined` is deferred
  and may be skipped if the player's role/incarnation changes or the player
  leaves. Do not use it for strict join-order logic; pick the channel that
  matches the requirement.
- **Staged logic.** "Last handler wins" and un-cancelling another plugin's veto
  do not translate. Design each handler to be independent and idempotent.
- **Owner thread.** Blocking or off-thread live access is invalid. There is no
  coroutine continuation carrying live objects automatically.
- **Custom roles.** The `custom-roles` template is PROPOSED only. There is no
  role-creation extension point; do not plan the port around it.
- **Harmony/reflection.** No dynamic patch surface is exposed. Such features
  need a documented event/policy or must be dropped.
- **Runtime status.** Passing `slforge validate` proves packaging structure, not
  that the plugin behaves correctly in the server.

## Verification checklist for the port

- [ ] `plugin.json` is API 2; `entryAssembly`/`entryType` match the built DLL.
- [ ] No `LabApi.*` or wrapper references remain.
- [ ] Each vetoing handler uses a pre-event that actually supports cancellation.
- [ ] Command permissions are explicitly checked or the command is intentionally
      public; queued commands use built-in permissions only.
- [ ] Config is JSON, with defaults that work when the file is missing/corrupt.
- [ ] Background and delayed work uses owner posting and re-resolves identity.
- [ ] Reload is safe: a new instance reads config; `OnDisabled` (or
      `OnUnregister` for `SLForgeModule`) releases your own resources.
- [ ] A real server run is recorded separately from static validation.

## Related

- [Migration from EXILED](Migration-EXILED.md).
- [Events](Events.md), [Commands](Commands.md),
  [Thread Safety](Thread-Safety.md), [Configuration](Configuration.md).
- [Public capability ledger](../SLFORGE-PUBLIC-CAPABILITIES.md) for verified vs
  unverified capabilities.
