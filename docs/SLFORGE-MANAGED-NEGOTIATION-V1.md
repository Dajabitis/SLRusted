# Managed native-service negotiation V1

An isolated method-only prototype is implemented; this is not part of
the accepted combined build. ABI 22 itself, its table fingerprint, the
required SetServiceDispatch export, legacy response status handling and
legacy drain layout are unchanged.

Use slforge-export --contract-v1 CONTRACT_JSON OUTPUT_DIR SDK_CSPROJ to
opt in, and --contract-v1-check for drift. Strict proxies require their V1
capability at construction and reject a schema with events during export.
The default exporter remains legacy, including existing event wrappers.
The V1 callback uses Cdecl and an explicit version plus pointer size.
Its operations open/close a host-issued epoch, bind/close a provider
capability, and invoke. Input and output are capped at 1 MiB per frame.
Each binding has a monotonic request counter and one cached response; at
most eight responses are retained across the runtime, with at most 256
live caller epochs and 64 bindings per epoch. Capacity is checked before
dispatch. A provider generation pins the immutable contract fingerprint
accepted at bind; checking that exact generation before retry repeats the
fingerprint guarantee without reevaluating immutable schema bytes.

| Choice | Compatibility | Ownership and lifecycle |
| --- | --- | --- |
| Add or reinterpret slots in ABI 22, or send a magic legacy method name | Existing assemblies and version checks might be broken; old callers could invoke an extension by accident. | The legacy call frame has no caller epoch and the shared drain has no provider generation. A different method name does not solve either. Reject this design. |
| Separately negotiated SetNegotiatedServiceDispatchV1 optional export | An old managed host simply lacks the export, as for other optional extension tables. An old plugin continues to use SetServiceDispatch. Explicitly strict wrappers refuse an old host without trying the legacy lane. | An owner-thread host retains caller-epoch and provider-binding capabilities through calls and cache replay. Use this design. |

## Generate for a standalone SDK DLL

For a compile-only, out-of-tree managed project, place an existing, matching
`SLForge.SDK.dll` at `sdk/SLForge.SDK.dll` in a fresh local kit. Use the SHA-256
from its verified build receipt, not a hash from an unknown replacement DLL:

```text
slforge-export --contract-v1-sdk-dll CONTRACT_JSON KIT_DIR SDK_SHA256
```

This checks the SDK pin and generates `wrapper/Generated.cs`,
`wrapper/Generated.csproj` and `wrapper/contract.json`. The output directory
must not already exist. The generated project references
`../sdk/SLForge.SDK.dll` without copying it locally; keep the two directories
together when moving the kit. A missing SDK stops managed builds with
`SLFSDK001` rather than resolving a different SDK. Recheck the SDK hash if
you move the kit before building it. The exporter does not invoke `dotnet`
in this mode. Restore/build the generated .NET 10 project explicitly under
the intended local NuGet configuration.

The wrapper source and contract are the same as the standard
`--contract-v1` mode, which still uses the SDK project reference. Compilation
does not load the native module, prove service dispatch or add a runtime
dependency to a host. Strict V1 still needs a matching registered provider
and an active negotiated caller scope.

### First deliverable: complete method lane or no feature

Limit the first increment to strict **method-only** contract bindings. No event
APIs are advertised until an opted-in event lane can carry and validate
provider generations at delivery. An exporter selecting the strict lane must
reject a contract with events rather than silently wiring legacy events.
Existing generated wrappers stay on the legacy route unless explicitly
regenerated in the strict mode.

- In crates/slforge-inprocess/src/production.rs, resolve the new export as
  optional like SetWorldApiV1, but do not append it to the ABI-22 records. In
  EntryPoint, validate a separate version, exact V1 table size and required
  callbacks before installing it; absence and rejected setup have distinct
  outcomes. Startup and shutdown must clear stale callbacks between runtimes.
- In PluginManager.Activate, bind an owner-created opaque epoch to each
  GenerationTag before plugin construction. Existing WithTag and TagScope
  carry ownership to supported callbacks. Close admissions on teardown before
  cancellation or OnDisabled; retire on activation rollback, unload, reload,
  and host shutdown. Strict invocations without a live current scope fail
  closed. A manifest ID or string supplied by the plugin is never authority.
  In-process plugins remain trusted code; this is lifecycle enforcement, not
  security isolation against native calls or reflection.
- The strict SDK captures the issuer epoch, checks the current owner scope,
  and binds through the optional lane using service ID, version and expected
  digest. The Rust owner stores an opaque per-epoch capability referencing
  GameApp::ServiceBinding. Reserve finite capacity and non-reused identities;
  avoid retaining retired managed objects. After a successful bind, every
  invoke checks both epoch and live provider before calling call_bound.
- Keep a strict reply cache separate from the legacy one. A short-buffer retry
  must match the exact epoch, host binding, request identifier, method and
  bytes; recheck current ownership and binding **before** replay. Retirement
  drops only entries owned by that epoch or registration. No fallback on
  missing method, schema mismatch or a stale binding. Do not lose other
  services' cached responses as collateral damage.

### Verified prototype (Windows, 15 December 2026)

- 16 Rust library tests plus 1 generated ABI table/fingerprint test, no
  failures or skips. Scoped strict Clippy and fmt, and production adapter
  cargo check --tests passed. The Rust owner-side tests cover rejected
  schema/foreign epochs, byte-matched exactly-once retries, invalidation of
  buffered responses on provider or caller retirement, unaffected calls from
  another epoch, and backpressure before mutation.
- The strict generated C# assembly and its drift check passed. A standalone
  managed fixture drove the real unmanaged EntryPoint setters and actual
  PluginManager load, Context.Services.Get and unload, with mock native
  callbacks. The test exercised incompatible version rejection, typed
  feature_unavailable/schema_mismatch at lookup (no legacy fallback), a
  strict short-buffer retry, and retirement before OnDisabled. The earlier,
  unrebuilt legacy WireShapes assembly worked before and after the optional
  feature was installed. In a separate managed-only copy of combined
  73ed30d2 sources, four existing System.Environment qualifications were
  required to avoid ambiguity with the World SDK. With those qualifications,
  the combined SDK/host built cleanly and the same fixture passed. The
  accepted combined checkout was not modified. No game server, Central or
  network was started.
- Embedded hostfxr acceptance: slforge::tests::real_managed_v1_callbacks_and_plugin_lifecycle
  passed (1 selected, 0 failures or skips) with real Rust production
  service and V1 callbacks, the actual managed host/PluginManager and
  generated strict methods wrapper. The fixture delivered a same-version,
  same-width reordered pair fingerprint and got schema_mismatch without
  invoking the service. An unrebuilt legacy wrapper then succeeded. The
  real 5,004-byte response forced a short-buffer retry while the Rust
  fixture counted exactly one call. OnDisabled got stale_epoch before it
  could re-enter; the final native call count was unchanged. This is an
  isolated hostfxr unit test without a game session, sockets or Central.
- Reproduce with slforge/tests/run-negotiation-real.ps1 using the existing
  Cargo target, local nethost.dll, a dedicated output folder and the
  pre-existing legacy WireShapes SDK DLL. It builds only the test and
  managed fixtures; it never launches slrusted as a server.
- Remaining gate: game-server startup/release acceptance is separate.
  The built-in Counter contract is eventful and remains legacy; the
  integration does not automatically link any new gameplay provider.

For the later event lane, collect stamped provider events once and route
them to bounded legacy and strict per-binding queues as appropriate. Gate
strict buffered events with event_for and live caller epoch immediately
before delivery. A strict wrapper never interprets the legacy shared drain.
