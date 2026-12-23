# Review closure matrix — 2026-12-23 second-pass and final handoff

**Scope:** static recheck of the 23:45 second-pass review items and the final
night-shift commits. No implementation, contract, test or configuration file was
edited for this recheck. No build, test, benchmark, CI job, server or game launch
was run. This file is a review record only.

**Labels used here:** `STATIC VERIFIED` means the cited files/lines were read at the
recorded snapshot and support the statement. `NOT RUN` means no execution evidence.
`OPEN`/`PARTIAL` describe closure, not runtime results.

## Final handoff snapshot

| Repo | Final handoff HEAD | Worktree at recheck | 23:45 review snapshot |
| --- | --- | --- | --- |
| SLForge-NextGen | `235ab1f6` | clean | `3fa654c4` (dirty) |
| SLForge-DX | `bfb43b89` | clean | `bfb43b89` |
| SLForge-Bench | `7996fdd5` | clean | `2e3d0612` (dirty) |

The earlier closure snapshot in this report was `abca0c4b`; the final handoff adds
five commits. The 23:45 review's NextGen and Bench heads were stale.

## Late commits since `abca0c4b` — docs/tooling only

| Commit | Files touched | Audit result |
| --- | --- | --- |
| `a66ddfab` | `docs/nextgen/stage5/COMMANDS-SERVICES-INVENTORY.md`, its JSON proposal | Documentation only |
| `282a0eab` | `docs/nextgen/stage5/COMMANDS-SERVICES-WORLD-ROUND.md`, its JSON proposal | Documentation only |
| `f0cd8f52` | This closure report | Documentation only |
| `965ef3d6` | `docs/nextgen/TESTING.md`, `docs/nextgen/reviews/TEST-INVENTORY-REV-0602.md`, `tools/slforge-nextgen/validation-report.txt` | Documentation plus a tooling report; no test source |
| `235ab1f6` | `docs/nextgen/STAGE4-RUNTIME-QUEUE.md` | Documentation only |

`git show --name-only` for each commit, and `git diff --stat abca0c4b..235ab1f6`,
show **no changes to production code, test source, generated C#/Rust, manifests,
workflows or fixtures**. The only non-`docs/` path is the static tooling report
`tools/slforge-nextgen/validation-report.txt`, which the task classifies as a
tooling report. Runtime remains **NOT RUN** throughout.

## Closure matrix

| Finding | 23:45 position | Static recheck at final snapshot | Label | Closure |
| --- | --- | --- | --- | --- |
| **REV-0001** — CI coverage | PARTIALLY FIXED | NextGen CI runs the managed SDK and NextGen suites (`.github/workflows/ci.yml:65-71`). DX CI runs those plus both Greenfield contract harnesses, analyzers and CLI tests (`.github/workflows/ci.yml:65-91`). Bench CI still runs only the legacy SDK managed suite (`.github/workflows/ci.yml:65-67`). The DX Linux gate script (`SLForge-DX/slforge/tests/DxLinuxGate/run-linux-dx-gate.sh`) is not referenced by a workflow, and no NextGen workflow references `tools/slforge-nextgen/validate.ps1`. DX itself records the remaining gap at `SLForge-DX/docs/dx/status/CI-MANAGED-GATES.md:5,49`. | STATIC VERIFIED (partial) | **OPEN / PARTIAL.** Bench, the DX Linux gate and ungated NextGen validators remain. CI execution: **NOT RUN**. |
| **REV-0600** — release fixture preflight | OPEN, HIGH | Release workflow runs the normal workspace tests and then `tools/release/package.py` with only `PLATFORM`/`EXTENSION` supplied (`.github/workflows/release.yml:48-56`). `package.py` always calls `require_release_fixtures()` (`tools/release/package.py:248`), which forces `SLRUSTED_STRICT_FIXTURES=1` and runs the strict preflight (`tools/release/package.py:89-98`). The preflight requires `SL_MANAGED`, a matching `SLRUSTED_TEST_DATA`, `SLFORGE_NETHOST`, `SLFORGE_GAMEPLAY_HOST` and `SLFORGE_TEST_LOG` (`crates/sl-proto/tests/release_fixture_preflight.rs:124-160`), none of which the workflow supplies. | STATIC VERIFIED | **OPEN, HIGH.** A fresh tagged release run still cannot satisfy the strict-fixture preflight as written. Release workflow: **NOT RUN**. |
| **REV-0601** — strict fixture gating | OPEN, HIGH | The shared guard remains fail-open by default: it asserts only when `SLRUSTED_STRICT_FIXTURES` is exactly `1`, otherwise it prints `skipped` and returns (`crates/sl-game/tests/fixture_guard/mod.rs:1-11`). No workflow contains `SLRUSTED_STRICT_FIXTURES`. No commit in `3fa654c4..235ab1f6` changes `crates/sl-game/tests`, so the fixture-gate arrangement reviewed at the snapshot was not changed. R2's exact 201-tests/29-files enumeration was not independently re-derived; at the final HEAD an isolated scan finds 82 `fixture_guard::missing` call sites in 35 `sl-game` test files. The fail-open behavior is directly confirmed regardless of that count. | STATIC VERIFIED | **OPEN, HIGH.** No strict-fixture CI gate exists; missing-fixture tests can still PASS. Test execution: **NOT RUN**. |
| **REV-0602** — test-count and commit-bound evidence | OPEN | A5's reconciliation (`docs/nextgen/reviews/TEST-INVENTORY-REV-0602.md`) records scan HEAD `f0cd8f52`: **159 tests / 26 test-bearing files**, versus the accepted Stage 3 baseline **141 / 22** at `6a608dae`, a **+18** test difference with no test removals. This recheck confirms the same counts by source scan at `235ab1f6` (30 C# files) and baseline `6a608dae` (26 C# files). `docs/nextgen/TESTING.md:69-82` records the 159/26 count and scan SHA. `STAGE4-RUNTIME-QUEUE.md:215-216,523,528-529` now cites 159/26 consistently. Accepted execution evidence remains the Stage 3 **141/141** at `6a608dae`; the 18 newer tests are **NOT RUN**. | STATIC VERIFIED (reconciled) | **Static evidence issue closed; runtime acceptance NOT RUN.** No 159-test runtime evidence exists. |
| **REV-0100** — compile blocker | FIXED IN SOURCE, runtime pending | The staged-copy binding is present in all three trees at `crates/slforge-nextgen-runtime/src/event.rs:377`. | STATIC VERIFIED (source) | Source fix verified; **build and tests NOT RUN**. Closure pending build. |
| **REV-0200 / REV-0201** — lethal `AfterDamage` reported zero | FIXED IN SOURCE, runtime pending | DX and Bench both compute `applied_amount = (pre_health - post_health).max(0.0)` at `crates/sl-game/src/session.rs:10380`, matching NextGen at line 10389. The regression exists at `crates/sl-game/tests/custom_items/damage_patch.rs:161` with fatal-hit assertions at lines 257-259; it is fixture-gated by an early return at lines 162-164. | STATIC VERIFIED (source) | Source fix verified; **build and lethal regression NOT RUN**. Closure pending execution. |

### Earlier NextGen commits reviewed (preceding final handoff)

`91ed024b` is already an ancestor of `3fa654c4`; it is listed because the 23:45
review flagged it as owing review after R4.

| Commit | Change | Static result | Runtime |
| --- | --- | --- | --- |
| `91ed024b` | Round-epoch monotonicity | `BeginSession` rejects an equal session (`slforge/nextgen/SLForge.NextGen.Runtime/Scheduling/RoundEpochSource.cs:68-72`) and a numerically older session (lines 74-78) without changing the current epoch. Regression at `slforge/nextgen/SLForge.NextGen.Tests/LifecycleTests.cs:135-149`. | **NOT RUN** |
| `436efe6b` | Accepted Stage 5 MVP event batch narrative | Documentation only. Records the 280-event EventKind reservation 79..358 as approved but not applied; no runtime/contract change is claimed (`docs/nextgen/STAGE5-WP0-EVENT-BATCH.md:1-7`). | **NOT RUN**; no implementation in this commit |
| `4e04e100` | Typed inventory commands/services design | Documentation only. Declares itself static design only (`docs/nextgen/stage5/COMMANDS-SERVICES-INVENTORY.md:1-8`). | **NOT RUN**; no implementation in this commit |
| `3b232da1` | Damage pre-cancellation: first non-empty reason | Rust `BeforeDamageArgs::cancel` now makes cancellation sticky and fills only an empty reason (`crates/slforge-nextgen-runtime/src/payload.rs:145-159`), with matching generated C# (`slforge/nextgen/SLForge.NextGen.Contracts/Generated/GeneratedEventContracts.g.cs:190-198`) and generator source. Regressions added at `crates/slforge-nextgen-runtime/tests/damage_slice.rs:281` and `slforge/nextgen/SLForge.NextGen.Tests/BeforeDamageCancellationTests.cs:15-75`. | **NOT RUN**; generator regeneration and builds not run |
| `5a471135` | World/round proposals aligned with cancellation ADR | Documentation only (`docs/nextgen/stage5/WORLD-ROUND-PAYLOAD-PROPOSALS.md` and JSON). | **NOT RUN**; no implementation in this commit |
| `0f3fc11e` | World/round commands and services design | Documentation only. Declares static design proposal, not implemented (`docs/nextgen/stage5/COMMANDS-SERVICES-WORLD-ROUND.md:1-8`). | **NOT RUN**; no implementation in this commit |
| `75de0cd2` | WP-0 EventKind reservation activation checklist | Documentation only. Reservation remains not applied (`docs/nextgen/stage5/WP0-ACTIVATION-CHECKLIST.md:1-3`). | **NOT RUN**; no implementation in this commit |
| `c28292ec` | Inventory proposal wording | Documentation only. | **NOT RUN** |
| `abca0c4b` | World/round command scope and receipt semantics | Documentation only (the two world/round design files). | **NOT RUN** |

The machine-readable event-batch proposal at `198491b1` and the accepted ADR record
at `75cc2859` predate the 23:45 snapshot; this recheck did not treat either as new
runtime evidence.

## Final handoff verdict

**Stage 4 is NOT ACCEPTED.** No Stage 4 build, runtime gate or CI execution ran in
this window. The late commits are documentation/tooling only, and the added Stage 4
tests have no runtime result.

- **Source-level items pass static recheck only:** REV-0100, REV-0200/0201,
  `91ed024b`, and the `3b232da1` cancellation change. None is BUILT, TESTED or
  RUNTIME VERIFIED.
- **REV-0602's static inventory evidence is reconciled** at 159 tests / 26 files;
  the accepted runtime evidence remains 141/141 at the Stage 3 tree. No runtime
  acceptance is claimed for the additional 18 tests.
- **Release remains blocked:** REV-0600 and REV-0601 are still OPEN, and REV-0001
  remains PARTIAL.
- **New Stage 5 work is design/documentation only.** It does not close any runtime
  or release blocker, and the documents themselves label the reservation and
  command surfaces as not applied/not implemented.
- The task-63 Bench harness state is unchanged by this recheck: **23 cases NOT RUN,
  0 MEASURED**; no benchmark evidence was produced or relabelled here.
