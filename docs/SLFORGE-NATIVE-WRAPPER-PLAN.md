# Native module wrappers: design and acceptance plan

**Status: proposal only.** No new service, wrapper generator, loader, event,
wire layout or content migration is enabled here. The desired call path is
C# plugin → generated C# wrapper → statically registered Rust service/module →
SLForge owner integration → the existing game state. Rust users can call typed
Rust code directly. A Rust shared-library ABI is a separate decision; this plan
does not require one.

## What already exists

| Source | Reuse | Boundary to address |
| --- | --- | --- |
| [slforge-modules](../crates/slforge-modules/src/lib.rs) | `GameModule`, `ModuleContext`, `GameApp`, explicit `Contract`, typed `Dto`, enum, method, event records; a built-in counter as the small example | Exact dependency versions must already be registered. Service lookup is by ID with a version check, **not** parallel versions of one ID. Roll back the module's services and scoped hooks on failed registration. Removal refuses live dependants. |
| [Exporter](../crates/slforge-modules/src/bin/slforge-export.rs) | The existing service mode enumerates built-in contracts and builds C# code. Separate `--game-tables` and `--game-tables-check` paths generate/check [GameTables.g.cs](../slforge/SLForge.SDK/GameTables.g.cs) and the [Rust fingerprint](../crates/slforge-inprocess/src/abi_fingerprint.rs). | A third-party service must not append slots to the global gameplay table. The game fingerprint covers generated records/tables, not every manually pinned event payload, nor an arbitrary service's schema. Preserve both layout tests and contract tests. |
| [Codec](../crates/slforge-modules/src/abi.rs), [service FFI](../crates/slrusted/src/slforge.rs) and [SlForgeNative](../slforge/SLForge.SDK/Plugin/Services.cs) | Length-checked little-endian values, scoped native token, request ID, error envelope, short-buffer retry, bounded event drain. Current transport limits are 1 MiB per individual input span/output, 256 drained events, ≤1024 bytes payload per event. | The retry is a cached response to the **same ID and bytes**, not a second invocation or an exactly-once guarantee across restart. A returned completed Task around synchronous Invoke does not schedule gameplay. Subscription retirement must cover handlers already copied for dispatch. |
| [Resources](../crates/slforge-inprocess/src/resources.rs), [costs](../crates/slforge-inprocess/src/cost.rs), [managed manager](../slforge/SLForge.InProcess/PluginManager.cs) | ResourceGate/access phases, PluginEpochs, bounded CommandQueue/BackgroundResults, generation tags, per-plugin operation costs, explicit unload. | Building blocks, **not** a ready-made caller identity or authorization boundary for every service. In-process code is trusted. `Service::call(&mut self, method, args)` has no live `Session`. Never manufacture one, store a world pointer, or re-enter a borrowed callback. |
| [Rust gameplay facade](../crates/sl-game/src/slforge_sdk.rs), [managed typed content](../slforge/SLForge.SDK/Plugin/PublicContent.cs), [session integration](../crates/sl-game/src/session.rs) | Existing typed item/effect registrations, serial and instance generations, player incarnations, scoped hooks, staged before-events, owner-deferred actions. | A service should reuse the one authoritative registry, not implement another timer wheel, ID allocator, physics model or client protocol. Static module registration is distinct from managed plugin load/reload. |

## Proposed implementation order and gates

1. **Freeze the export model.** Extend the explicit Rust contract description
   with a versioned schema, service/API fingerprint, dependency list, bounded
   field types, null/enum policies and per-method execution mode. Keep wire
   names separate from C# names. Represent the exported AST by numeric and
   semantic types rather than interpreting arbitrary source text. Validate all
   names, reserved words, duplicate overloads, cyclic DTOs, invalid lengths,
   depth, service and namespace/file collisions before generating anything.
   Deterministic sorting, canonical serialization and output hashes must be
   invariant under discovery order. Preserve explicit DTO field and method
   parameter ordinals and include them in the hash; never alphabetize positional
   wire fields. Never export private Rust fields or
   serialize raw pointers, `usize`, or compiler layout.
2. **Generate codecs and a typed binding, not another host.** Use a shared
   type visitor for both readers and writers, unique nested variable names,
   and explicit reader-by-ref propagation. The current string replacement for
   `ref r` does not parameterize primitive list reads; nested writers reuse
   `item`. Evaluate all payloads including event-only lists. Check remaining
   bytes and per-type limits *before* allocating lists; reject trailing bytes,
   invalid UTF-8/booleans and non-finite numeric inputs where disallowed. Emit
   DTOs, enums, typed service methods, typed disposable subscriptions and
   stable errors per (service, major version) in independent output paths.
   Supply `--check` semantics and a consumer compilation test, covering
   primitive, enum, DTO, nested and empty lists and two services sharing a
   namespace. Keep the existing counter contract working. No host ABI bump
   for a purely additive, independently negotiated service contract.
3. **Bind identity and dependency lifetime.** Topologically register static
   modules before dependants; reject cycles, missing versions, and duplicate
   services as one failed startup unit. If a batch fails, reverse the newly
   created registrations only. Resolve wrappers by exact service ID, version,
   schema hash and active module generation. Bind the caller to a host-issued
   plugin epoch; do not trust a plugin ID supplied in the payload. Add explicit
   versioned transport support if the existing bridge cannot authenticate this
   scope. Resolve unavailable services at bind time with an actionable error.
   Pin the provider kind too. The current service bridge falls back to the
   managed provider on any `not_found`, not just a missing service. A missing
   method or domain error must not run a second implementation. Test an ID
   collision with an instrumented provider and assert only one invocation.
   The production service GameApp currently starts inside Runtime::start
   with the managed host; this is not the independent Rust SDK example.
   Keep one registry and make the managed adapter optional. Test Rust-only
   startup when CoreCLR is absent or not enabled, with no duplicate service.
4. **Separate queries from gameplay writes.** Pure service queries may return
   synchronously from module state or an immutable, versioned snapshot.
   A queued write first returns admission or a bounded rejection. At the next
   legal owner phase recheck caller and provider generations, command permit,
   round, entity identity, type registration, item serial plus generation or
   effect generation. Resolve live handles through the borrowed game API and
   publish a typed completion (success, stale, unavailable, rejected or error).
   Do not hold a service borrow while dispatching callbacks. Background work
   consumes immutable bounded snapshots only. Drop or reject results with
   retired epochs; no silent success or indefinite completion on overflow.
5. **Make subscriptions and reload transactional.** Atomically check the
   generation and install each handler; unwind partial startup on any failure.
   Register via `register_module_with_bus` using the real session bus and
   unregister from that same bus. The service-only convenience registration
   currently creates and drops a temporary bus; a successful subscription
   there does not prove delivery. Verify live delivery, failed-start rollback
   and absence after teardown with the actual bus.
   Dispatch via the outermost bounded drain, not recursively on nested Invoke.
   Recheck generation and disposal on delivery, including already buffered
   events. Stop admissions, retire epochs, cancel jobs and complete waiters;
   dispose subscriptions, unregister content with exact generations while
   gameplay access is valid, then release the managed instance. Dependants
   stop before providers. Static Rust code replacement requires a rebuilt
   process. Do not equate dropping a host after pointers are cleared with
   successful in-game resource cleanup.
6. **Only after those gates, pilot CustomEffectsAndItems.** First a read-only
   listing and a sample typed lookup against the existing registries, then an
   owner-queued grant, then one item-use → effect instance transition. Preserve
   interaction with existing typed plugins and no invented client IDs. Compare
   old and proposed behavior on identical script inputs: cancelled use, same
   serial after replacement, stacked independent states, tick/expiry order,
   role swap, disconnect, round reset, provider retirement, reload and
   overload. Never enable both mutators for the same action. Keep the old
   implementation selectable until the new one passes rollback and parity.

## Release evidence required for a future implementation

- Golden binary vectors in both languages and independent schema hash checks;
  negative malformed lengths, stale contracts and short-buffer retry without
  a duplicated state mutation. Run game-table drift and event layout tests too.
- Actual generated consumer in the production CoreCLR loader, one Rust caller
  against the same implementation, live owner-loop tests and teardown with
  pending work. Test cycles, failed registration, reentrant event callbacks,
  saturation and stale callbacks already copied before disposal.
- Record admission failures, event drops, memory, active handlers after reload,
  latency and allocations per operation. Compare managed wrappers with direct
  Rust calls by layer, not by claiming microbenchmarks imply server TPS.
