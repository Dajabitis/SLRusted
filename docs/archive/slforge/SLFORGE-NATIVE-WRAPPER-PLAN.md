# Native module wrappers: design and acceptance plan

**Status: static wrapper export and Rust-owner negotiation are available;
managed transport negotiation is still pending.** The wrapper takes the same
explicit versioned Rust contract a statically linked module registers.
Generated C# exposes its expected fingerprint as constant metadata but still
calls the existing ABI 22 bridge without negotiating. Rust-only consumers can
enforce the schema and provider lifetime directly in GameApp, with no CoreCLR.
There is no arbitrary native DLL/SO loader, ABI table expansion, new gameplay
module, or content migration in this change.

## Native owner-side acceptance boundary

- Contract::fingerprint returns SHA-256 over a versioned canonical wire model
  independent of the host ABI-22 fingerprint. Service ID/version are included;
  exposed DTO/enum/method/event definitions are sorted by wire name. DTO fields
  and method parameters keep positional order. A same-width reorder changes the
  fingerprint even with the same service version. Generated file paths and
  managed aliases are not schema input. Canonical encoding begins with the
  UTF-8 bytes SLForge native service schema, NUL, v1, NUL. Each string is a
  u32 little-endian byte length followed by UTF-8 bytes. After the service ID
  and u32 version come four counted sections (DTOs, enums, methods, events).
  Their entries encode name, then counted (name, type) fields, counted
  (name, i32 LE) enum values, counted (name, type) arguments plus result type,
  or payload type respectively. Enum names and their values are included.
- Bind once with GameApp::bind_service using provider ID, version and the
  consumer's expected fingerprint. Use call_bound for immediate and queued
  calls; it validates the exact current provider registration before dispatch.
  Do not auto-rebind or fall back on a negotiation or stale-binding failure.
- Use drain_stamped_events and validate at point of delivery with event_for.
  A captured event belongs only to its original still-live provider, not to
  the next registration with the same service ID/version/hash.
- Bindings are local owner-side capabilities, not cross-process tokens,
  plugin authentication or caller-epoch verification. The Rust owner API has
  no request replay cache. Hosts that cache replies must retain the binding
  and check_binding before replay (and retain/check caller epoch).
- The production ABI-22 bridge still uses the legacy call, shared drain and
  cache. A compatible future opt-in route needs to bind caller epoch and
  provider generation, validate the retry association before returning cached
  bytes, and carry a generation association to managed event delivery without
  changing legacy drain layout. Generated metadata alone does not enforce this.

## Export and verify a linked contract

1. Author a Rust type implementing GameModule, register its explicit Contract
   and Service via ModuleContext, and statically register that module with your
   host. For Rust-only code, the same provider can be registered into a GameApp
   and invoked through its typed Rust API without CoreCLR. This is not a claim
   that the production server loads native gameplay modules with SLForge off.
2. Emit the **same registered Contract** as JSON using serde_json. Generate
   the C# source/project/DLL with the command below, or embed the same
   slforge_modules::export::generate API in your module's export executable.
   Use an owned output directory and a distinct namespace per contract in
   this tool version. Reference the generated .NET 10 assembly from your C#
   plugin and obtain the typed service through Context.Services.Get.
3. Use --contract-check on the same input/output to compare generated source,
   project and manifest; no build and no writes. The project embeds the
   resolved SDK project path, so compare on the same checkout/machine.
   The service ID and version remain the on-wire identity: comparison is
   an export-time gate, not a production handshake or provider-generation check.

```powershell
$env:CARGO_TARGET_DIR = 'D:\SLRusted-build-cache\target'
$sdk = 'slforge/SLForge.SDK/SLForge.SDK.csproj'
$contract = 'slforge/tests/wrapper-fixtures/wire-shapes.json'
$out = 'D:\SLRusted-build-cache\native-module-wrapper-night\wire-shapes'
cargo run --locked --offline --jobs 2 -p slforge-modules --bin slforge-export -- --contract $contract $out $sdk
cargo run --locked --offline --jobs 2 -p slforge-modules --bin slforge-export -- --contract-check $contract $out $sdk
$env:WireShapesSdk = Join-Path $out 'bin/Release/net10.0/SLForge.Fixture.WireShapes.dll'
dotnet run --project slforge/tests/wrapper-fixtures/WrapperFixture.csproj -c Release
```

## What already exists

| Source | Reuse | Boundary to address |
| --- | --- | --- |
| [slforge-modules](../../../crates/slforge-modules/src/lib.rs) | `GameModule`, `ModuleContext`, `GameApp`, explicit `Contract`, typed `Dto`, enum, method, event records; a built-in counter as the small example | Exact dependency versions must already be registered. Service lookup is by ID with a version check, **not** parallel versions of one ID. Roll back the module's services and scoped hooks on failed registration. Removal refuses live dependants. |
| [Exporter](../../../crates/slforge-modules/src/bin/slforge-export.rs) | The existing service mode enumerates built-in contracts and builds C# code. Separate `--game-tables` and `--game-tables-check` paths generate/check [GameTables.g.cs](../../../slforge/SLForge.SDK/GameTables.g.cs) and the [Rust fingerprint](../../../crates/slforge-inprocess/src/abi_fingerprint.rs). | A third-party service must not append slots to the global gameplay table. The game fingerprint covers generated records/tables, not every manually pinned event payload, nor an arbitrary service's schema. Preserve both layout tests and contract tests. |
| [Codec](../../../crates/slforge-modules/src/abi.rs), [service FFI](../../../crates/slrusted/src/slforge.rs) and [SlForgeNative](../../../slforge/SLForge.SDK/Plugin/Services.cs) | Length-checked little-endian values, scoped native token, request ID, error envelope, short-buffer retry, bounded event drain. Current transport limits are 1 MiB per individual input span/output, 256 drained events, ≤1024 bytes payload per event. | The retry is a cached response to the **same ID and bytes**, not a second invocation or an exactly-once guarantee across restart. A returned completed Task around synchronous Invoke does not schedule gameplay. Subscription retirement must cover handlers already copied for dispatch. |
| [Resources](../../../crates/slforge-inprocess/src/resources.rs), [costs](../../../crates/slforge-inprocess/src/cost.rs), [managed manager](../../../slforge/SLForge.InProcess/PluginManager.cs) | ResourceGate/access phases, PluginEpochs, bounded CommandQueue/BackgroundResults, generation tags, per-plugin operation costs, explicit unload. | Building blocks, **not** a ready-made caller identity or authorization boundary for every service. In-process code is trusted. `Service::call(&mut self, method, args)` has no live `Session`. Never manufacture one, store a world pointer, or re-enter a borrowed callback. |
| [Rust gameplay facade](../../../crates/sl-game/src/slforge_sdk.rs), [managed typed content](../../../slforge/SLForge.SDK/Plugin/PublicContent.cs), [session integration](../../../crates/sl-game/src/session.rs) | Existing typed item/effect registrations, serial and instance generations, player incarnations, scoped hooks, staged before-events, owner-deferred actions. | A service should reuse the one authoritative registry, not implement another timer wheel, ID allocator, physics model or client protocol. Static module registration is distinct from managed plugin load/reload. |

## Remaining implementation order and gates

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
   and explicit reader-by-ref propagation. The implemented list codec supplies
   distinct nested locals, local reader references and helpers for event-only
   collections. It checks element count against remaining wire bytes before
   allocation. Still extend validation to all identifier/type collisions and
   add a production contract fingerprint and negotiation gate. Check remaining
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

## Verified Windows negotiation slice (15 December 2026)

- 12 Rust library tests plus 1 generated ABI table/fingerprint test, no
  failures or skips. The schema vector is independently derived; the
  same-width reorder is rejected before the mutator. Re-registering the
  same contract invalidates the old queued binding and buffered event,
  leaves the unrelated service bound, and admits the fresh provider.
- Scoped strict Clippy and fmt passed. Generated C# WireShapes DLL built
  without errors or warnings; contract drift, game-table drift and the
  independent managed codec fixture passed. The generated schema constant
  was checked at emission. No managed runtime negotiation was exercised.

## Verified Windows slice (14 December 2026)

- Offline Rust: 9 slforge-modules tests, 1 ABI table/fingerprint drift test,
  strict Clippy for the touched Rust crate. Direct Rust Counter calls, event
  lifetime/removal and dependency checks execute without CoreCLR.
- Generated WireShapes DLL built with no errors/warnings. Independent C#
  consumer validated nested primitive arrays (including empty elements), DTO
  and enum lists, typed primitive event delivery, and rejection of an
  impossible wire length. Export drift and ABI 22 table/fingerprint checks
  passed. No ABI 22 table slots, records, interest bits or event IDs changed.
- Managed SDK: 445 assertions. The event dispatcher now does the retired-tag
  check and install under the same lock, and checks that a copied subscription
  remains installed before invoking it. Tests cover disposal and retirement
  during an event batch; they are not a full native-module reload guarantee.
- Live CoreCLR smoke used the existing server binary from 36a42348, with this
  checkout's freshly generated Counter DLL and freshly built host, SDK and
  normal C# UnifiedPlugin. Offline loopback passed typed Counter DTO, enum,
  collection, event and error, managed Weather bridge and ordered plugin/module
  disable. No new Rust server binary was built.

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
