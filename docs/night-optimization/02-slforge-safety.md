# 02 — SLForge memory / FFI / thread safety

Branch: `opt/night-02-slforge-safety`  
Base: `7956bc30a3e548d09522faf6d81c502e75ddd92b`

## Goal and scope

Harden the in-process managed plugin boundary without changing gameplay, wire protocol,
architecture or the shape of the public `Host::start` API. Native game state stays owned by
Rust; managed code keeps calling the same direct synchronous ABI. No ECS, shared scheduler,
global lock, `Mutex<Session>`, IPC or generic command queue was introduced.

The managed C# sources were intentionally left unchanged. The enforcement boundary is the Rust
side of the ABI, where raw pointers, thread affinity and reentrancy actually cross.

## Problems found

1. Managed statics cache native function pointers and context addresses. `Runtime` used to own
   those contexts in `Box`es, so a pointer retained after `StopHost` pointed at freed memory.
2. `GameApiContext` declared `unsafe impl Send + Sync` and produced `&mut` from raw pointers.
   That only asserted a single-thread invariant; it did not enforce it and allowed aliasing on
   reentrant calls.
3. Reentrancy was a flat flag. A nested dispatch could observe `REENTRANT_ALLOWED` after the
   inner callback returned, reopening game state while the outer callback was still active.
4. Service dispatch (`service_call` / `service_drain`) did not check the host gate or owner
   thread before creating `&mut GameApp`, and built slices from managed pointer/length pairs
   without bounded lengths or null checks.
5. Player generations were bumped on removal, but object generations were never retired when
   an object disappeared, so a cached stale handle could become valid again if an id was reused.
6. `Host::call_managed_service` could be reached from a CLR worker thread or after shutdown,
   because only the server-side callers were gated.

## What changed

### `crates/slforge-inprocess/src/production.rs`

- Added `ApiGate`: owner `ThreadId`, `AtomicBool active`, `AtomicU8 event_depth`.
  `check()` rejects foreign threads and closed hosts before any context is touched.
- Replaced the flat reentrancy flag with a depth-counting `EventGuard`. Nested dispatch keeps
  game state closed until the outermost callback returns; the `u8` depth is bounded and a
  guard restores the depth on unwind.
- `Host::start` keeps its signature and creates the gate internally. `Host::gate()` shares it
  with the server crate. `shutdown()` closes the gate before invoking managed teardown, so
  teardown cannot reenter Rust with a live context.
- Every Rust-side managed entry point (`command`, player/connection events, damage, game-api
  setup, shutdown) now calls `check()` first. `call_managed_service` returns status `2` before
  constructing its ABI argument block if the gate rejects the call; the CLR fixture test asserts
  this from a foreign thread.
- Sequential `BeforeDamage` semantics are unchanged: handlers still run in bus order and later
  handlers see earlier damage/cancellation changes.

### `crates/slrusted/src/slforge.rs`

- `GameApiContext` no longer implements `Send`/`Sync`. It uses `Cell`/`RefCell` and shared
  references from raw pointers, making thread affinity visible to the type system. A negative
  trait assertion (`static_assertions::assert_not_impl_any!`) locks this in; the dev-dependency
  is recorded in `crates/slrusted/Cargo.toml` and `Cargo.lock`.
- `ApiGate` is also checked in `check_ready()`; a stale or foreign-thread call returns status
  `1` (unavailable) before dereferencing game-state pointers.
- Both ABI contexts are intentionally leaked once installed (`Box::leak`) and their addresses
  are published in `GAME_API_CTX` / `SERVICE_CTX`. Every entry point validates the incoming
  address against the installed atomics before dereferencing. Managed code may keep the
  pointers after shutdown; a closed gate makes them inert instead of dangling.
- `ServiceContext` holds `&'static RefCell<GameApp>` plus `OnceLock` slots for the gate and
  `Arc<Host>`; no raw `&mut GameApp` or borrowed host pointer remains.
- Added `CallSlot`, a single-flight `Cell<bool>` guard. Nested game-API or service FFI calls
  return status `1` instead of creating a second mutable borrow of the same context.
- Extracted `HandleRegistry`. Player generations still bump on removal; object generations are
  retired when `object_exists` observes the object missing. Unknown ids never gain a generation,
  so forged handles stay invalid.
- Validated all managed buffers: null/length checks, UTF-8 checks, caps of 32 KiB for service
  and method names, 1 MiB for arguments and 1 MiB for output. `write_out` also checks the
  output length before copying and reports the required size through `out_written`.
- Status codes are named constants matching `SLForge.SDK.SlForgeGame.Check`:
  `0` OK, `1` unavailable, `2` stale/invalid handle, `3` bad argument.
- `Runtime::drop` clears the manual game-state window before managed teardown.
- Added regression tests for stale player handles, retired object handles, nested FFI rejection
  and the negative `Send`/`Sync` assertion.

## Complexity and overhead

- Gate check: one relaxed/acquire atomic load plus one `ThreadId` comparison per managed entry.
- Event nesting: one atomic read-modify-write on enter and one fetch-subtract on exit, bounded
  by `u8::MAX`; no allocation.
- `CallSlot`: one `Cell<bool>` replace and reset; no locking, no allocation.
- Handle validation: average `O(1)` `HashMap` lookup, same as before.
- `Box::leak`: at most two small allocations per `Runtime::start`, kept for the process lifetime
  by design. This trades a small fixed leak for removal of a use-after-free class.

No global lock, scheduler, queue or cross-thread sharing was added. Hot-path gameplay code that
does not touch SLForge is unaffected.

## Verification

Commands run from this worktree (heavy Cargo commands through `D:\SLRusted-night\run-locked.ps1`):

- `cargo check -p slforge-inprocess -p slrusted --all-targets` — passed.
- `cargo fmt --all -- --check` — passed.
- `$env:RUSTFLAGS='-D warnings'; cargo clippy --workspace --all-targets` — passed with no warnings.
  The first invocation hit the harness timeout and was rerun to completion.
- `$env:RUSTFLAGS='-D warnings'; cargo test --workspace` — passed.
- Targeted `cargo test -p slforge-inprocess -p slrusted` — passed.
- `git diff --check` — passed before committing.

Regression coverage:

- `api_gate_rejects_foreign_threads_and_closed_host` — wrong-thread and closed-host rejection,
  including idempotent close.
- `nested_event_guards_keep_game_state_closed_until_the_outermost_call` — a nested dispatch no
  longer reopens game state; this would fail with the old flat flag.
- `event_nesting_is_bounded` — depth overflow is rejected and state recovers.
- `managed_plugin_lifecycle_and_real_event_bus` (CLR-fixture gated) — foreign-thread `command`
  is rejected and foreign-thread `call_managed_service` returns `2` without invoking managed code.
- `player_handles_are_rejected_after_removal` — stale player handles are rejected.
- `object_handles_are_retired_when_the_object_disappears` — stale object handles stay stale.
- `nested_api_calls_are_rejected_without_aliasing` — the second FFI call is refused.
- `game_api_context_is_not_thread_safe_by_type` — compile-time negative trait assertion.
- Existing `managed_plugin_changes_real_session_damage` and
  `plugin_damage_hook_modifies_or_cancels_the_real_damage_pipeline` still pass, confirming
  sequential `BeforeDamage` behavior.

The CLR fixture tests are environment-gated. In the final verification environment the
required `SLFORGE_INPROCESS_*` / `SLFORGE_NETHOST` variables were not set, so those tests
compiled and returned early in skip mode. No new managed-runtime fixture run was collected for
this change; the ungated Rust tests above cover the new guards directly.

## Performance claims

No performance improvement is claimed or measured. The performance audits mark FFI call rates,
CLR thread counts, event dispatch cost, GC pressure and SLForge on/off impact as `NOT_MEASURED`.
The existing `ffi-bench` numbers are historical fixture measurements, not measurements of these
guards. This change adds a small fixed number of atomic operations and bounds checks per call;
any throughput claim needs a before/after run on the same machine.

Benchmark commands to collect that evidence later (after preparing the managed fixture as in
`slforge/tests/run-inprocess.ps1`):

```powershell
$env:SLFORGE_NETHOST = '<path to official nethost.dll>'
$env:SLFORGE_INPROCESS_DIR = '<path to SLForge.InProcess/bin/Release/net8.0>'
& D:\SLRusted-night\run-locked.ps1 cargo run --release -p slforge-inprocess --bin ffi-bench -- $env:SLFORGE_NETHOST $env:SLFORGE_INPROCESS_DIR
```

## Risks, conflicts and unfinished work

- Arbitrary nested `Session` dispatch is **not** declared safe. Nested FFI is rejected at the
  boundary, but full nested reentrancy would require reworking `Session` ownership. This is not
  attempted here.
- The two leaked contexts remain addressable for the process lifetime. They are fenced by the
  gate, but the small allocation is never reclaimed.
- Object generations are retired only when an object is observed missing through
  `object_exists`. There is still no central `World::destroy` / `clear_scene` hook; adding one
  would let the registry retire generations eagerly on destruction. Proposed, not implemented.
- `read_input` still relies on the managed ABI contract that input buffers stay readable for the
  duration of the synchronous call. Rust can bound and validate lengths, not arbitrary pointers.
- Plugins that relied on nested game-API calls now receive status `1` (managed side throws
  "Game state is not available in this callback"). This is intentional boundary hardening.
- No protocol, physics, gameplay-value or managed-C# files were changed, so no merge conflict
  with gameplay/protocol tasks is expected.
- `README.md` and `PLAN.md` were intentionally not touched, per the task restriction that only
  this task report be added. This is a deliberate deviation from the usual AGENTS.md rule.

## Commit list

- `0c63bf870f4e519cd9170c310587b4b6f859203b` — `Harden SLForge ABI boundaries`
  (code and tests).
- The report commit follows this one. A file cannot contain the hash of the commit that adds
  it, so the current final HEAD should be read with `git rev-parse HEAD` after the report commit.
