## Managed transport increment: separate, optional V1

This is a proposal, not production behavior. ABI 22 itself, its table
fingerprint, the required SetServiceDispatch export, legacy response status
handling, and legacy drain layout are unchanged.

| Choice | Compatibility | Ownership and lifecycle |
| --- | --- | --- |
| Add or reinterpret slots in ABI 22, or send a magic legacy method name | Existing assemblies and version checks might be broken; old callers could invoke an extension by accident. | The legacy call frame has no caller epoch and the shared drain has no provider generation. A different method name does not solve either. Reject this design. |
| Separately negotiated SetNegotiatedServiceDispatchV1 optional export | An old managed host simply lacks the export, as for other optional extension tables. An old plugin continues to use SetServiceDispatch. Explicitly strict wrappers refuse an old host without trying the legacy lane. | An owner-thread host retains caller-epoch and provider-binding capabilities through calls and cache replay. Use this design. |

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

### Acceptance and follow-on

One real bridge proof must use the optional host export, a strict generated
C# wrapper and a native service, while also checking a pre-existing generated
legacy wrapper. In a no-V1 host, the strict wrapper refuses before a legacy
call is issued, while the legacy wrapper still works. In a V1 host, a same-size
DTO field reordering is rejected before mutation; the matching binding calls
once through a short-buffer retry. Retire/re-register the caller/provider
before replay: old binding/reply fails; a fresh binding succeeds, and an
unrelated still-live binding is unaffected. Test-only controls can replace
providers; production does not gain a plugin API for replacing static modules.

For the later event lane, collect stamped provider events once and route
them to bounded legacy and strict per-binding queues as appropriate. Gate
strict buffered events with event_for and live caller epoch immediately
before delivery. A strict wrapper never interprets the legacy shared drain.
