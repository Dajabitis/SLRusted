# SLForge NextGen — Progress

Status: **Stage 3 ACCEPTED for the bounded Q-01..Q-05 scope (2026-12-23); Stage 4 static preparation committed, all Stage 4 runtime gates NOT RUN.** Q-02..Q-04 were executed on Windows and Linux; Q-05 was executed on Windows only and is **witness-only** (test-harness reflection registration, not production plugin registration). Independent Q-06 returned PASS for the bounded scope. Linux Q-05, production registration runtime, multi-plugin native ON, game-client launch, full workspace suite and Linux DX/DX host runtime gates remain NOT RUN. Evidence is in `D:\SLRusted-Coordination\SLForge-Acceptance-2026-12-23\stage3-windows\`. Stage 4 is described in [STAGE4-PLAN.md](STAGE4-PLAN.md); its gates remain NOT RUN, the heavy slot is released to Sem, and no Stage 4 gate is accepted.

Local commits (not pushed):
- `0acc4198` — Stage 1: NextGen contract foundation and damage vertical slice.
- `f826636f` — Stage 1 checkpoint (tag `stage1-checkpoint-f826636f`).
- `53b93980` — Stage 2: opt-in NextGen before-damage bridge, parity fixtures, strict identity gate.
- `74de9019` — Stage 2 checkpoint (tag `stage2-checkpoint-74de9019`), preserved.
- `27a03f93` — Stage 2→3 checkpoint (tag `stage3-checkpoint-27a03f93`), preserved.
- `6a608dae` — Stage 3 acceptance: runtime fixes, witness files and acceptance records; local commit only, no push, merge or release.
- `e630e41e` — Stage 4 plan and acceptance boundaries.
- `05d7cf6b` — Stage 4 static: supported plugin registration service and multi-owner tests.
- `b69b6885` — Stage 4 static: supported-registration native witness, cross-platform launcher and acceptance records.

## Baseline

- Source repository: `D:\SLRusted-Coordination\SLRusted-15.0-PB2`, branch `integration/15.0-pb2` (never modified).
- Implementation base commit: `21c7007893e9b33ed832d0405c1264f962757b06`.
- Research baseline: `0ec0ca93e071311803cf750ba1f230bd3febbe85`.
- Worktree/branch: `D:\SLRusted-Coordination\SLForge-NextGen` / `feature/slforge-nextgen`.
- D: free space at start: > 300 GiB (floor 50 GiB, never approached).

## Stage 1 (20:35–21:00, control point f826636f)

- 682-event catalog (30 domains, 78 allocated EventKinds 1..78, 83 routes, 84 public methods, 806 aliases); only `BeforeDamage` and `AfterDamage` executable.
- Damage vertical slice, typed results/revisions, command idempotency, lifecycle, owner-thread guard, clock/epoch, scheduler, Rust mirror.
- 72 C# tests / 13 files, 12 Rust tests; contract validator 327 checks / 0 failures / 1 documented warning; 27 static PowerShell checks.
- Independent static review; runtime NOT ACCEPTED.

## Stage 2 (21:00–21:15, control point 74de9019)

### Contracts — task-7
- Identity verified against `f826636f`: IDs, order, aliases, routes, EventKinds, public methods, implemented flags unchanged.
- Dry-fire collision resolved: canonical `SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE` keeps `InventoryDryFiringWeapon`; duplicate `SLF3.INVENTORY.DRYFIR_WEAPON.PRE` used the approved Stage 2 public name `ExiledInventoryDryFiringWeapon` with `source.catalogPublicName` provenance (D-014; renamed neutrally to `InventoryDryFireWeapon` in Stage 3, D-016). No ID, EventKind, route or in-world implementation was added.
- New strict generated C#↔Rust identity gate compares all fields/order/counts; negative drift self-test rejected 13/13 mutations at Stage 2 (16/16 at Stage 3).
- Stage 2 validator: 334 checks, 0 failures, 0 warnings; generator `--check` current.

### Greenfield host integration — task-8
- Proposal-only `ProposalOnlyBeforeDamageBridge` (D-015) and `HostCombatantIdentity`; `SLFORGE_NEXTGEN_BEFORE_DAMAGE=1`, captured once per `GameHost`, default OFF.
- Bridge never commits, never touches `IDamageWorld`; with no handlers the native seed is returned unchanged; native remains sole HP/damage owner.
- Identity maps durable playerId + incarnation + netId to an opaque EntityId; connection fallback only when durable fields are all zero; absent attacker is `EntityId.None`.
- `SLForge.NextGen.Tests` references `Host.Game` (transitively builds Host.Loader/Host.Packages/SDK).

### Rust parity and differential — task-9
- 5 Rust semantic gaps closed (depth status, UTF-16 damage-type length, cancellation reason detail, admission victim detail, revision-precondition details); 7 partial items documented at Stage 2 (closed in Stage 3).
- 19 language-neutral fixtures, a std-only Rust differential runner and a C# counterpart consuming the same fixtures; exact error details and traces compared.
- `STATE-OWNERSHIP.md`: native Rust session is sole HP owner; C# orchestrates pre-phase only; Rust NextGen crate is an unwired reference/test mirror.

### Lifecycle and scheduler — task-10
- Closed-tombstone reporting fixed: `RunDue`/scheduler no longer skip a closed queued entry without classifying it (`Cancelled` vs stale generation); reentrancy guard verified.
- 6 new scheduler edge tests.

### Tests and DX — task-11
- 100 C# tests / 19 files, including direct `PostDispatchTruncated` depth tests, Greenfield ingress ON/OFF tests, C# differential runner, and `SLForge.Testing` virtual-clock/scheduler scaffold.
- 10 bridge test methods moved from static to public instance methods so the reflection runner discovers them.
- `TESTING.md`, `slforge/nextgen/README.md`; `SLForge.Testing` is a member of the solution (four projects total).

### Independent review — task-12
- `BUILD-SEQUENCE.md` Stage 2 commands; `reviews/INDEPENDENT-REVIEW.md` §7; `ACCEPTANCE.md` R25–R36.
- stage2-01..04 closed; LOW stage2-05 (native legacy witness env scrub) and follow-up stage2-07 (static test discovery guard) remained at Stage 2 exit.

## Stage 3 (2026-12-23 ~21:15+)

**Outcome: ACCEPTED — bounded runtime scope (Q-01..Q-05).** Windows and Linux builds and tests passed; Q-05 is a Windows-only witness-only native ON observation. The independent Q-06 review returned PASS with no code/test defect.

### Contracts and generated identity — task-13 (Agent 1)
- D-016 applied: duplicate dry-fire public name is the neutral `InventoryDryFireWeapon` / `InventoryDryFireWeaponArgs`; ID, aliases, EventKind, counts and the canonical dry-fire target are unchanged. D-014 remains historical.
- Contract identity preserved against the Stage 2 checkpoint; `BeforeDamage` / `AfterDamage` completeness audit added (`CONTRACT-COMPLETENESS.md`); no 682-event contract payload change and no mass implementation. The native D-017 wire work is recorded as additive integration work.
- Validator now **336 checks, 0 failures, 0 warnings**; strict identity gate **16/16** negative drift mutations rejected; generator current.
- Q-01 EventKind gate fixed for D-017: the frozen SDK source snapshot 1..77 remains untouched and order/value-preserving; only the sanctioned `AfterDamage = 78` additive member is allowed. Provenance/SHA-256 recorded in `NEXTGEN-CONTRACTS.md`.

### Native post-commit path and safe activation — task-14 (Agent 2)
- D-017 production activation: OFF runs the direct legacy path; ON registers a production `legacy-compat` lowest-priority adapter. NextGen pre-handlers run first, then the authentic legacy subscribers run exactly once with the resulting amount and sticky cancellation. Zero NextGen handlers still reach legacy; registration failure fails closed to direct legacy; dual NextGen+legacy registration is logged as two deliveries.
- Native Rust remains sole HP owner. `BeforeDamage` now carries a unique non-zero admission id; native issues it at admission and preserves it across cancel/commit. `AfterDamage` is emitted once only after an accepted `Outcome::Damaged`/`Outcome::Death` real commit, with authoritative applied amount, victim revision and killed flag; cancel, validation failure, rejection, save and no-op emit none. Fatal commits count as one accepted commit.
- Additive ABI/wire only: `BeforeDamageInputV2` (72 B, trailing `u64 damage_id`), optional `before_damage_id`, and appended `after_damage` callback (`AfterDamagePostV1`, 96 B); `Events` 672→688 with new callbacks at offsets 672/680. All old offsets/fields are unchanged; shorter tables never see the new callbacks. `AfterDamage` is advertised only when NextGen is active and its route is enabled; the v2 pre callback is likewise NextGen-gated. OFF leaves the legacy v1 path.
- C# post ingress is read-only and never commits, retries or rolls back: `AfterDamageIngress` → `GameNotifications` → `NextGenAfterDamageDispatcher`, with a bounded 4096-entry duplicate guard and handler-fault isolation. Native startup subscribes only when requested and refuses an explicit private-after request without a supporting table.
- Private gates: `SLFORGE_PRIVATE_BEFORE_DAMAGE=1` (native pre ingress) and `SLFORGE_PRIVATE_AFTER_DAMAGE=1` (native post ingress), default OFF, both captured at startup. `SLFORGE_NEXTGEN_BEFORE_DAMAGE=1` remains the host activation flag.
- Focused native tests in `crates/sl-game/tests/custom_items/damage_patch.rs` and `crates/sl-plugin-api` (pre/post id correlation, one post per accepted commit, cancel none, fatal once) executed and passed 1/1 each on Windows and Linux in Q-04. C# host E2E tests are counted under task-17.

### Rust parity and fixtures — task-15 (Agent 3)
- Closed the seven remaining partial behavioral divergences reviewed at Stage 2; success/error predicates aligned.
- Added 7 Stage 3 differential fixtures (cancel, failed commit, validation failure, generation mismatch, explicit pins, clamp, post-field after pre-adjust) for **26 fixtures total**; grammar/README/linter current.
- Rust remains sole game-state owner; `STATE-OWNERSHIP.md` updated to the landed D-017 path.

### Lifecycle, scheduler and identity — task-16 (Agent 4)
- D-018 scheduler budget: default **1024** dequeued entries per game-clock tick, shared across `RunDue` calls in the same tick, reset only on a real tick change; carry-over preserves `(dueTick, sequence)`, pending state and leases; repeat re-arm happens before the callback; `int.MaxValue` is the explicit legacy-unbounded opt-out; `CarriedOver`/`BudgetExhausted` telemetry appended. This is a cost bound, not a queue-growth bound.
- Zero-delay callback reentrancy/starvation guard, global task release on generation unload, and bounded-work tests added (`SchedulerBudgetTests` 8, `LifecycleGlobalTaskTests` 4, `LifecycleIdentityReuseTests` 7).
- D-021 identity-reuse audit found no identity-semantics defect. Durable `(playerId, incarnation, netId)` wins over connection id; deterministic 64-bit FNV-1a digest; fallback/durable domains separated; all-zero → `EntityId.None`; collision/fallback/session limits documented. No semantic change without a future ADR.

### Tests and DX — task-17 (Agent 5)
- D-019: automatic static-`[Test]` discovery guard wired into `validate.ps1`, with self-test rejecting static classes/undiscoverable methods; discovered-vs-executed accounting in the runner. stage2-07 closed.
- Final inventory: **141 C# `[Test]` methods in 22 test-bearing files (26 C# files total)** = Stage 1: 72 + Stage 2: 28 + Stage 3: 41. **26 fixtures.** **15 Rust tests** in the runtime crate plus 2 native AfterDamage checks. All executed and passed in Q-03/Q-04.
- New host E2E: `HostAfterDamageE2ETests` (7) drives the real unmanaged v2 pre ingress and post ingress through `GameHost.ForTests` with the native id `native-dmg-00000000000000000042`, authoritative snapshot, veto/uncommitted no-post, duplicate suppression, handler-fault isolation, OFF/route gating. The native commit boundary is explicitly simulated. Separate `AfterDamageIngressTests` (5) cover the dispatcher; `SchedulerLoadTests` (4) cover scheduler broad load.
- `HostBridgeTests` rewritten for D-017: ON NextGen then legacy once; zero NextGen still legacy; cancellation observed; false "legacy skipped" and typed failure propagation removed.
- TESTING/README/SLForge.Testing docs reconciled to final inventory.

### Independent review — task-18 (Agent 6)
- `reviews/INDEPENDENT-REVIEW.md` §8, `ACCEPTANCE.md` (R37–R49), `BUILD-SEQUENCE.md` Stage 3, and the Stage 3 simulation/review baseline.
- Audit findings: stage3-01 MEDIUM (AfterDamage advertised when NextGen OFF) fixed by clearing/gating the offer; stage3-02 LOW (death revision/killed before accepted kill) fixed; stage3-03 EventKind gate mismatch fixed; stage3-04 host gating/ingress coverage added. **No open HIGH/CRITICAL and no open Stage 3 code/test defects.**
- stage2-05 closed (legacy witness scrub now clears both NextGen env flags); stage2-07 closed by D-019. stage3-05/stage2-06 (PROGRESS/BUILD-QUEUE stale wording) were lead-fixed at final sign-off.
- Residual non-blocking static gap: no assertion of the exact `GetGameEvents` advertisement for the after-only route shape; that shape is unreachable through valid native startup. Q-05 (native ON scenario) was later executed at witness-only scope on Windows after the lead commissioned it.

## Static evidence (actually executed at the final tree)

| Check | Result |
|---|---|
| `python -I -B tools/slforge-nextgen/validate_contracts.py` | PASS — 336 checks, 0 failures, 0 warnings |
| `python -I -B tools/slforge-nextgen/contract_identity_gate.py --self-test` | PASS — strict identity, 16/16 negative drift mutations rejected |
| `python -I -B tools/slforge-nextgen/generate_contracts.py --check` | PASS — outputs current |
| `powershell -NoProfile -ExecutionPolicy Bypass -File tools/slforge-nextgen/validate.ps1` | PASS — 29 passed, 0 warnings, 0 failed; 141 tests / 22 test-bearing files (26 total); discovery guard scan and self-test PASS |
| Differential fixture lint | PASS — 26/26 |
| Independent Stage 3 audit | IMPLEMENTED + STATIC VERIFIED; no open HIGH/CRITICAL; no open code/test defects |

These prove identity, consistency and static hygiene only. They do **not** prove compilation or runtime behaviour.

## Runtime evidence (executed 2026-12-23)

| Gate | Result | OS |
|---|---|---|
| Q-02 | **PASS** — solution and Host.Game build 0 warnings / 0 errors | Windows + Linux |
| Q-03 | **PASS** — 141/141 C# tests; accounting OK; no skips; discovery equals PASS labels | Windows + Linux |
| Q-04 | **PASS** — 15/15 runtime tests (12 + 3), 0 ignored; focused native checks 1/1 each; strict Windows custom-items provenance | Windows + Linux |
| Q-05 | **PASS — WITNESS-ONLY** — native health 100→95; pre 10→8; legacy 8→5; one correlated post; 688-byte ON offer | Windows only |
| Q-06 | **PASS — bounded scope** — independent audit; no blocking code/test defect | n/a |

Evidence logs and hashes: external archive
`D:\SLRusted-Coordination\SLForge-Acceptance-2026-12-23\stage3-windows\`. The
witness-only boundary, production-registration gap, Linux Q-05 non-execution,
single-plugin limit and other exclusions are recorded in `ACCEPTANCE.md`,
`BUILD-QUEUE.md` and `BUILD-SEQUENCE.md`.

## Not run / out of scope

- Linux Q-05 native ON witness.
- Runtime use of the now-statically-implemented supported plugin-facing NextGen
  registration; production activation remains unverified and the flag stays OFF
  outside controlled tests.
- Multi-plugin native ON, game-client launch, full workspace suite, DX Q-DX-07,
  Linux DX and Benchmark measurements.
- Paths/changes were not pushed, merged, tagged or released; Stage 3 acceptance
  was saved locally as `6a608dae`, and Stage 4 static preparation as `05d7cf6b`
  and `b69b6885` on `feature/slforge-nextgen`. No Stage 4 runtime gate is
  accepted.

Commands, expected output, gate labels and stop conditions: `BUILD-QUEUE.md` and `BUILD-SEQUENCE.md`. No game/server was started; no other process was stopped.

## Acceptance position

**ACCEPTED — bounded Stage 3 scope (Q-01..Q-05); Q-05 witness-only.** Not accepted for production/public activation, Linux native Q-05, multi-plugin ON, full workspace or Benchmark. Stage 2 checkpoint `74de9019` and Stage 1 checkpoint `f826636f` remain intact; the bounded Stage 3 acceptance was saved as local commit `6a608dae`.
