# SLForge NextGen — foundation for the damage vertical slice

> **Status: STAGE 3 IMPLEMENTED + STATICALLY VERIFIED; NOT ACCEPTED.** No build
> or test has been executed for this tree. Tests are prepared but **UNRUN**; see
> [TESTING.md](../../docs/nextgen/TESTING.md) and the pending entries in
> [BUILD-QUEUE.md](../../docs/nextgen/BUILD-QUEUE.md). Nothing in this directory
> should be quoted as passing evidence until the queue has been run and reviewed.

SLForge NextGen is an **additive** layer for SLForge: one machine-readable event
contract, generated C#/Rust views, and a small runtime that demonstrates the
full damage pipeline end to end. It does not replace the existing Rust Core,
Greenfield Host, or CoreCLR/SDK event ingress. A **proposal-only** NextGen
`BeforeDamage` host bridge exists behind `SLFORGE_NEXTGEN_BEFORE_DAMAGE=1` (off
by default). Under D-017, ON keeps one managed pre-damage path: NextGen handlers
run first, then the production `legacy-compat` row runs the authentic legacy SDK
loop once with the resulting amount and sticky cancellation; the bridge itself
never dispatches `AfterDamage`. The native `AfterDamage` post-commit ingress is
separate and gated by `SLFORGE_PRIVATE_AFTER_DAMAGE`. No production plugin
registers NextGen handlers yet, so this remains a preview/test path, not
production wiring; replacing the legacy damage path remains a follow-up.

## Layout

| Path | Purpose |
|---|---|
| `slforge/nextgen/contracts/` | Hand-edited contract source (`events.v3.json`) plus the deterministic generator, identity validator and golden snapshot. |
| `slforge/nextgen/SLForge.NextGen.Contracts/` | Generated C# contract types and descriptors. Do not hand-edit generated files. |
| `slforge/nextgen/SLForge.NextGen.Runtime/` | C# runtime: event dispatch, damage slice, typed results/revisions, generation lifecycle, owner-thread guard, scheduler, round epoch. |
| `slforge/nextgen/SLForge.NextGen.Tests/` | Executable test harness for the damage vertical slice, host bridge and differential fixtures. No xUnit/mock dependencies; now transitively references `Host.Game` for the in-process bridge tests. |
| `slforge/nextgen/SLForge.Testing/` | Test-only support: virtual game clock, deterministic scheduler harness with per-tick budget, deterministic ids, fault plans and the after-damage ingress harness. Owns no production policy. Member of `SLForge.NextGen.sln`. |
| `crates/slforge-nextgen-contracts/` | Rust view of the same contract (generated). |
| `crates/slforge-nextgen-runtime/` | Rust mirror of the damage pipeline's observable semantics. |
| `tools/slforge-nextgen/` | Static tooling: contract identity validator and `validate.ps1`. |
| `docs/nextgen/` | Decisions, build queue, testing guide, review and acceptance records. |

## Quickstart

Prerequisites: .NET 10 SDK (build/test only) and Python 3 (static validation only).
The test harness itself has **no direct NuGet dependencies** — no xUnit, NUnit,
MSTest, or mocking package. It does reference the Greenfield `Host.Game` project
for the in-process bridge tests, so building tests transitively builds
`Host.Game` and its host/loader/package/SDK dependencies (unsafe host code) and
may need their packages restored.

```powershell
# Static validation only (safe while builds are frozen). Python is optional;
# the script reports WARN if it is absent and FAIL if the contract validator is missing.
powershell -NoProfile -File tools/slforge-nextgen/validate.ps1
# On a machine with PowerShell 7:
pwsh -NoProfile -File tools/slforge-nextgen/validate.ps1

# Deferred build and test commands — run only when the build queue is opened:
dotnet build slforge/nextgen/SLForge.NextGen.sln -c Release --no-restore
dotnet run --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release

# Static contract identity and generation:
python -I tools/slforge-nextgen/validate_contracts.py
```

The exact queue entries, prerequisites, and acceptance criteria live in
[BUILD-QUEUE.md](../../docs/nextgen/BUILD-QUEUE.md). See
[TESTING.md](../../docs/nextgen/TESTING.md) for the scenario-to-test matrix, the
harness contract (exit codes, filters, output) and the list of unverified
assumptions.

## Architecture

### One contract, two generated views

`slforge/nextgen/contracts/events.v3.json` is the single hand-edited source. It
carries the full 682-event target catalog, preserves existing SLForge `EventKind`
values 1..77 and their routes, and allocates `AfterDamage = 78` additively. A
deterministic generator produces the C# and Rust views; a static identity
validator and golden snapshot are the build gate. Unallocated catalog entries
have no runtime implementation in this increment.

### Damage pipeline

A damage action is a revisioned command bound to a generation-owned entity. The
pipeline is:

1. **Admission** — the action must arrive on the owner thread and the target
   entity/revision/generation must be current.
2. **`BeforeDamage` dispatch** — handlers run in deterministic order:
   handler priority descending, then stable generation/plugin ID ordinal, then
   subscription sequence. Order is independent of plugin load or subscription
   arrival order.
3. **Staging and veto** — each handler receives a private staged copy of the
   pre-event proposal. It may modify the amount or set the canonical
   `IsAllowed = false`. If a handler throws, only its own staged changes are
   rolled back; the exception is isolated and reported, and dispatch continues.
   A veto from a successful handler is sticky.
4. **Validate** — the committed amount must be finite, non-negative and within
   bounds, and entity/revision preconditions must hold. A cancelled or rejected
   action performs no world mutation and raises no `AfterDamage`.
5. **Commit** — compare-and-swap on entity revision; cancelled or rejected
   operations do not advance revisions.
6. **`AfterDamage`** — emitted only after a successful commit, as a read-only
   snapshot. Handlers cannot mutate it.

### Numeric and identity semantics

The committed damage amount is the only quantity that mutates world state. A
cancelled action leaves the world, the entity revision and all handlers'
observed state unchanged. A stale/reused entity or a revision mismatch returns a
typed `Stale`/`RevisionMismatch` result rather than throwing.

### Commands and results

Commands return a shared typed `OperationResult` with stable error codes. A
command carries an idempotency key; replaying a completed command returns the
original result and does not re-apply the damage. See
[`SLForge.NextGen.Runtime/Commands`](SLForge.NextGen.Runtime) and the decisions
in [DECISIONS.md](../../docs/nextgen/DECISIONS.md).

### Lifecycle, threads and time

Every subscription and timer is owned by a generation token and is revoked when
that generation is disabled/unloaded, even if the plugin never disposes its
handle. In-flight dispatch leases may complete, but no new handler acquisition
may start after unload. Deferred work checks generation, `RoundEpoch` and an
explicit token before running; only explicitly global work may outlive a round.
The owner-thread guard rejects calls from foreign threads with a typed failure
instead of queueing silently.

### Trusted in-process limitation

Plugins are trusted in-process CoreCLR code. Exception isolation and read-only
snapshots protect consistency and availability; they are **not** a security
sandbox. A malicious plugin can still call arbitrary .NET APIs, block the owner
thread or corrupt shared memory. Read-only `AfterDamage` is enforced by the
generated get-only payload; reflective write attempts are refused and covered
by `DamageImmutabilityTests` (see [TESTING.md](../../docs/nextgen/TESTING.md)).
Full isolation would require a separate process/ALC boundary and is out of
scope.

## Testing

`SLForge.NextGen.Tests` is a console program, not a `dotnet test` project. It
discovers **public instance** `[Test]` methods on non-static classes by
reflection, runs them in stable order, prints `PASS`/`FAIL` lines with a summary
that includes a `TOTAL` line and an `ACCOUNTING:` line (discovered, executed,
passed, failed, skipped, and OK/MISMATCH). It exits non-zero on any failure, a
discovery/execution mismatch, a non-zero skip, or if no tests were discovered.
A static test class would be skipped by the runner, so
`tools/slforge-nextgen/test-discovery-guard.ps1` (also run by `validate.ps1`,
including its own self-test) statically rejects any `[Test]` the runner cannot
discover. Use `--filter <substring>` to narrow a run and `--list` to print the
inventory; the `--list` count must equal the static inventory.

The current inventory is **141 `[Test]` methods across 22 test-bearing files**
(26 C# files in the tests project including the runner and support code),
covering the damage pipeline, event dispatch, revision/stale-entity checks,
command idempotency, owner-thread admission, post-payload immutability,
generation unload, round epochs, deterministic deferred scheduling and its
per-tick budget/load scenarios, direct post-dispatch truncation, the in-process
Greenfield host bridge (D-017 semantics), the after-damage ingress dispatcher,
host post-commit end-to-end scenarios through the real unmanaged pre/post
ingress and the `GameHost.ForTests` seam, the lifecycle/global-task and
identity-reuse cases, the `SLForge.Testing` support library, and the C#
differential fixture consumer (26 fixtures, including post-commit
capture/no-post cases). All tests are **prepared but unrun**: 72 Stage 1, 28
Stage 2 and 41 Stage 3 so far. The scenario matrix, real-semantics audit,
known gaps and exact deferred commands are in
[TESTING.md](../../docs/nextgen/TESTING.md).

## Evidence status (this increment)

| Check | Status |
|---|---|
| Source inspection | Done by authors/reviewer as recorded in their reports |
| Static contract identity + `validate.ps1` | **PASS (static only)** — Q-01 at the Stage 3 final tree: contract validator 336 checks / 0 failures / 0 warnings; `validate.ps1` 29 passed / 0 failed (including the test-discovery guard scan and self-test); 141 `[Test]` methods / 22 test-bearing files (26 C# files) inventoried. Not a build or test run. |
| C# build | PENDING (Q-02) |
| C# tests | PENDING (Q-03) |
| Rust build/tests | PENDING (Q-04) |
| Independent review / acceptance | PENDING (Q-06) |

No game or server was started, no network call was made, and no existing
runtime mechanism was modified in this increment.
