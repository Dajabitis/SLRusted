# SLForge NextGen — Project State

**Observed at:** 2026-12-23 (Europe/Moscow), after Stage 3 execution and bounded acceptance
**Source commit:** `21c7007893e9b33ed832d0405c1264f962757b06` (`integration/15.0-pb2`, clean at worktree creation)
**Worktree / branch:** `D:\SLRusted-Coordination\SLForge-NextGen` / `feature/slforge-nextgen`
**Control points:** Stage 1 `f826636f` / tag `stage1-checkpoint-f826636f`; Stage 2 `74de9019` / tag `stage2-checkpoint-74de9019` (both intact)
**Status:** STAGE 3 **ACCEPTED — bounded Q-01..Q-05 scope** (Windows + Linux for Q-02..Q-04; Windows-only witness-only Q-05). Production activation, Linux Q-05, multi-plugin ON, game-client launch, full workspace suite and Benchmark are NOT RUN / not accepted. Stage 4 is **prepared, static phase only** — see [STAGE4-PLAN.md](STAGE4-PLAN.md); the heavy slot is released to Sem.

## Scope of the completed vertical slice

Stage 3 extends and closes the damage vertical slice without rewriting Rust Core, the Greenfield Host or the CoreCLR boundary:

1. preserve contract identity; apply the neutral D-016 dry-fire public name; audit `BeforeDamage`/`AfterDamage` completeness;
2. make NextGen activation safe (D-017): production legacy compatibility, no silent subscriber loss, no double dispatch; add the additive native post-commit `AfterDamage` path and the C# ingress that only dispatches it;
3. close the remaining Rust/C# semantic divergences and grow the differential fixtures to 26;
4. bound scheduler work per tick (D-018), audit zero-delay reentrancy, generation-unload task release and entity-id reuse (D-021);
5. close the static test-discovery guard (D-019), accounting, host E2E and load tests;
6. independently review the Stage 3 tree and specify exact Windows/Linux build/test gates.

The full 682-event catalog remains an identity-preserving target. Only the damage slice plus `BeforeDamage` (pre) and `AfterDamage` (post) are wired; the remaining 680 events are **not** implemented.

## Trusted in-process limitation

Plugins execute on the owner thread inside the same CoreCLR process as the host, with the same .NET trust boundary. Exception isolation and read-only snapshots protect consistency and availability; they are **not** a security sandbox. A malicious in-process plugin can still call arbitrary .NET APIs, block the owner thread, or corrupt shared state.

## Single-owner and dispatch invariants

- The native Rust game session is the **sole owner of HP and the sole applier of damage**. The C# Greenfield host/NextGen runtime orchestrates the pre-phase and forwards the native post-commit report; it never stores HP or applies damage. The Rust `slforge-nextgen-runtime` crate is a reference/test mirror and must never be wired as a second HP store. See `STATE-OWNERSHIP.md`.
- Native `BeforeDamage` carries a unique non-zero admission id and is unchanged by cancel/commit. Native `AfterDamage` is emitted **once** only after an accepted real `Damaged`/`Death` commit, with authoritative applied amount, victim revision and killed flag. Cancel, validation failure, rejection, no-op or save emit none. C# never synthesizes, retries, rolls back or duplicates the post event.
- Default OFF (`SLFORGE_NEXTGEN_BEFORE_DAMAGE` unset or not `"1"`) uses the direct legacy path. ON (and successful registration) runs NextGen pre-handlers, then the authentic legacy loop exactly once, including with zero NextGen handlers; a NextGen cancellation is sticky and still reaches legacy. Failed activation falls closed to direct legacy. Registering the same subscriber through both NextGen and legacy is logged/documented as two deliveries, not silently hidden.
- Explicit native routes remain opt-in: `SLFORGE_PRIVATE_BEFORE_DAMAGE=1` for the v2 pre callback and `SLFORGE_PRIVATE_AFTER_DAMAGE=1` for the post callback, both default OFF. The v2 pre and post callbacks are advertised only when NextGen is active and the corresponding route is enabled; the OFF path keeps the legacy v1 behavior. Native startup refuses an explicit after request when the table does not negotiate both appended callbacks.
- `AfterDamage` addition is additive ABI/wire only: existing fields/callback offsets are preserved; older shorter tables never see the new tail. The events table grows 672→688 bytes.
- Scheduler default budget is 1024 dequeued entries per game-clock tick (D-018), shared across `RunDue` calls in a tick; this is a cost bound, not a queue-growth bound. D-021 found no identity-semantics defect and claims no collision-free/authorization-grade identity.

## Evidence status at the final tree

- Contract validator: **336 checks, 0 failures, 0 warnings**.
- Strict generated C#↔Rust identity gate: **PASS**, **16/16** negative drift mutations rejected; generator `--check` current. The frozen SDK EventKind 1..77 snapshot is preserved and only the D-017 `AfterDamage = 78` additive member is allowed.
- `validate.ps1`: **29 passed, 0 warnings, 0 failed**; **141 C# tests in 22 test-bearing files** (26 C# files total); discovery guard scan and self-test PASS; 26 fixtures; 15 Rust runtime tests.
- Independent Stage 3 review: **IMPLEMENTED + STATIC VERIFIED** and later **Q-06 PASS for bounded scope**; no open HIGH/CRITICAL and no open Stage 3 code/test defects; remaining items are documented limits. See `reviews/INDEPENDENT-REVIEW.md` §8 and `ACCEPTANCE.md`.
- Stage 3 host E2E tests use the real unmanaged v2 pre and post ingress with an explicitly simulated native commit boundary. They are not native game-state evidence. **Q-05** separately observed one native commit with a witness-only handler registration (health 100→95; pre 10→8; legacy 8→5; one correlated post).
- **Q-02** PASS on Windows + Linux (0 warnings / 0 errors); **Q-03** PASS 141/141 with accounting OK; **Q-04** PASS 15 runtime tests + focused native checks on both OSes; **Q-05** PASS witness-only on Windows; **Q-06** PASS bounded. Evidence is in `D:\SLRusted-Coordination\SLForge-Acceptance-2026-12-23\stage3-windows\`.
- `SLForge.NextGen.sln` has four projects (Contracts, Runtime, Tests, Testing). Tests references `Host.Game`, so Q-02 transitively builds Host.Game → Host.Loader/Host.Packages/SDK; the restore/build was verified in both OSes.

See `AGENT-STATUS.md`, `PROGRESS.md`, `DECISIONS.md`, `HOST-INTEGRATION.md`, `STATE-OWNERSHIP.md`, `TESTING.md`, `BUILD-QUEUE.md`, `BUILD-SEQUENCE.md`, `ACCEPTANCE.md` and `reviews/INDEPENDENT-REVIEW.md`.

## Deliberate boundary of this increment

This increment is now a bounded runtime acceptance, not a production release. Q-02..Q-04 ran on Windows and Linux; Q-05 ran on Windows at witness-only scope using a test-only reflection seam. No game-client launch or production server activation occurred. No push, merge or release occurred, and Sem's working tree remains untouched. Production plugin registration, Linux native Q-05, multi-plugin ON, full workspace suite and Benchmark remain out of scope and NOT RUN.
