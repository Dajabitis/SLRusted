# SLForge NextGen — Project State

**Observed at:** 2026-12-23 (Europe/Moscow), Stage 3 final static tree
**Source commit:** `21c7007893e9b33ed832d0405c1264f962757b06` (`integration/15.0-pb2`, clean at worktree creation)
**Worktree / branch:** `D:\SLRusted-Coordination\SLForge-NextGen` / `feature/slforge-nextgen`
**Control points:** Stage 1 `f826636f` / tag `stage1-checkpoint-f826636f`; Stage 2 `74de9019` / tag `stage2-checkpoint-74de9019` (both intact)
**Status:** STAGE 3 IMPLEMENTED AND STATICALLY VERIFIED — **RUNTIME ACCEPTANCE PENDING / NOT ACCEPTED**. Builds and tests have never been run.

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
- Independent Stage 3 review: **IMPLEMENTED + STATIC VERIFIED**; no open HIGH/CRITICAL and no open Stage 3 code/test defects; remaining items are non-blocking harness gaps. See `reviews/INDEPENDENT-REVIEW.md` §8 and `ACCEPTANCE.md`.
- Stage 3 host E2E tests use the real unmanaged v2 pre and post ingress with an explicitly simulated native commit boundary. They are not native game-state evidence; no native ON scenario exists.
- **Q-02** (solution/Host.Game build), **Q-03** (141 C# tests), **Q-04** (15 Rust tests plus focused native AfterDamage checks), **Q-05** (native ON host witness; unavailable) and **Q-06** (final acceptance) remain **PENDING / NOT RUN**. Files are compile-unverified.
- `SLForge.NextGen.sln` has four projects (Contracts, Runtime, Tests, Testing). Tests references `Host.Game`, so Q-02 transitively builds Host.Game → Host.Loader/Host.Packages/SDK and may require an offline restore.

See `AGENT-STATUS.md`, `PROGRESS.md`, `DECISIONS.md`, `HOST-INTEGRATION.md`, `STATE-OWNERSHIP.md`, `TESTING.md`, `BUILD-QUEUE.md`, `BUILD-SEQUENCE.md`, `ACCEPTANCE.md` and `reviews/INDEPENDENT-REVIEW.md`.

## Deliberate boundary of this increment

This is an implementation and static-audit milestone, not a runtime acceptance. No cargo/dotnet build, test run, game launch or server start has occurred. No push, merge or release has occurred, and Sem's working tree remains untouched. Live acceptance requires Q-02..Q-04 output, a commissioned native ON witness if the unmanaged end-to-end claim is to be accepted, and final reviewer sign-off.
