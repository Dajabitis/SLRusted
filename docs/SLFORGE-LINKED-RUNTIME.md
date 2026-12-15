# SLForge linked Rust runtime (P0)

Startup is opt-in. In the application folder's `SLForge/slforge.toml`:

```toml
enabled = true
mode = "rust-only"
```

The main configuration's explicit `[slforge]` values override these keys individually.
Restart to change modes. `enabled = false` (the default) always disables the runtime;
setting a mode alone never enables it. Unknown mode strings fail configuration parsing.
Existing Rust struct literals for `SlForgeSettings` need `mode: Default::default()`
or struct update syntax.

| Enabled mode | Linked modules | CoreCLR |
| --- | --- | --- |
| `core-only` | none | no |
| `rust-only` | yes | no lookup, assembly, managed game context, or tokens |
| `managed-only` | none; exported linked services are unavailable | required |
| `hybrid` (default when enabled) | yes, in the same registry used by managed callbacks | required |

A failed enabled startup logs its diagnostic and leaves the server without an
active SLForge runtime. Hybrid never silently downgrades to a partial runtime.

## Execution

- `Runtime::start` is the production entry, not a second demo host. It binds a
  single owner-thread `GameApp` and the existing Mirror event bus. The same
  application backs managed service calls if the managed path is enabled.
- Trusted statically linked modules declare an ID, nonzero version and exact
  module dependencies via `GameModule`. Reject duplicates, missing providers,
  dependency version mismatches and cycles before registration. Among ready
  modules choose by ID; retire in reverse registration order.
- A module can call `ModuleContext::bind_dependency` during registration to
  obtain a binding to a declared provider. The service contract checks its own
  ID, version and SHA-256 schema. Calls recheck the concrete provider generation.
  In Rust-only mode, `slforge status` and `slforge list` invoke the linked
  counter-status consumer, which reads the live Counter through that binding
  and decodes the result in Rust without a managed round trip.
- A failed registration, including an unwinding initializer, removes that
  module's services and subscriptions; previously registered modules retire
  in reverse. This is not a sandbox or recovery from process aborts, bad
  destructors, or arbitrary external side effects. Keep initializers local.
- Graceful shutdown passes the live event bus for explicit group removal.
  Drop without the bus invalidates subscriptions by expiring their leases;
  dead callback storage is pruned by dispatch or a later subscription.

## Embedded acceptance

With the shared Cargo target selected and the coordinator's build slot:

```text
cargo test --locked --offline --jobs 2 -p sl-config --lib native_runtime
cargo test --locked --offline --jobs 2 -p slforge-modules --lib
cargo test --locked --offline --jobs 2 -p slrusted --bin slrusted slforge::tests::native_runtime -- --nocapture
cargo test --locked --offline --jobs 2 -p slrusted --bin slrusted slforge::tests::runtime_can_restart_repeatedly_without_retaining_hosts_or_tokens -- --exact --nocapture
```

The last test requires a matching Release host folder in `SLFORGE_INPROCESS_DIR`,
a real native library at `SLFORGE_NETHOST` and `SLRUSTED_STRICT_FIXTURES=1`
to reject missing fixtures. It covers legacy hybrid restarts and managed-only.
The Rust-only test uses the same test binary in an isolated child process and
checks actual loaded modules before startup, during operation and after shutdown
(Windows: GetModuleHandleW; Linux: /proc/self/maps). It does not start the server,
bind a socket or prove operation on an OS without .NET installed.

No mandatory ABI-22 changes, external DLL/SO loader, native hot unload or strict
service-event protocol are part of this gate. Embedded acceptance is not a
game executable, network, client, Linux or performance acceptance report.
