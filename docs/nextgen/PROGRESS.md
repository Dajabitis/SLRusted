# SLForge NextGen — Progress

Status: **Stage 2 implemented, committed and statically audited; build/test acceptance PENDING (NOT ACCEPTED).** No build, test, game or server has been run at any point.

Local commits (not pushed):
- `0acc4198` — Stage 1: NextGen contract foundation and damage vertical slice.
- `f826636f` — Stage 1 checkpoint (tag `stage1-checkpoint-f826636f`).
- Stage 2 integration — see `git log` on `feature/slforge-nextgen`; the Stage 2 closeout commit follows the implementation commit. No push, merge or release.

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

## Stage 2 (21:00–21:15)

### Contracts — task-7
- Identity verified against `f826636f`: IDs, order, aliases, routes, EventKinds, public methods, implemented flags unchanged.
- Dry-fire collision resolved: canonical `SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE` keeps `InventoryDryFiringWeapon`; duplicate `SLF3.INVENTORY.DRYFIR_WEAPON.PRE` uses the approved new public name `ExiledInventoryDryFiringWeapon` with `source.catalogPublicName` provenance. No ID, EventKind, route or in-world implementation was added (D-014).
- New strict generated C#↔Rust identity gate compares all fields/order/counts; negative drift self-test rejects **13/13** mutations.
- Validator: **334 checks, 0 failures, 0 warnings**; generator `--check` current.

### Greenfield host integration — task-8
- New proposal-only `ProposalOnlyBeforeDamageBridge` (D-015) and `HostCombatantIdentity`.
- `SLFORGE_NEXTGEN_BEFORE_DAMAGE=1`, captured once per `GameHost`, default OFF. ON dispatches only the NextGen pre-phase and skips legacy damage subscribers; OFF preserves the legacy path.
- Bridge never commits, never touches `IDamageWorld`, and never emits `AfterDamage` (no native post hook). With no handlers, the native seed is returned unchanged; native remains sole HP/damage owner.
- Identity maps durable playerId + incarnation + netId to an opaque EntityId; connection fallback only when durable fields are all zero; absent attacker is `EntityId.None`.
- `SLForge.NextGen.Tests` now references `Host.Game` (transitively builds Host.Loader/Host.Packages/SDK), so the test project is no longer zero-dependency.

### Rust parity and differential — task-9
- 5 Rust semantic gaps closed (depth status, UTF-16 damage-type length, cancellation reason detail, admission victim detail, revision-precondition details); 7 partial items documented.
- 19 language-neutral fixtures, a std-only Rust differential runner (2 test functions covering all 19) and a C# counterpart that consumes the same fixtures; exact error details and traces compared.
- `STATE-OWNERSHIP.md`: native Rust session is sole HP owner; C# orchestrates pre-phase only; Rust NextGen crate is an unwired reference/test mirror.

### Lifecycle and scheduler — task-10
- Closed-tombstone reporting fixed: `RunDue`/scheduler no longer skip a closed queued entry without classifying it (`Cancelled` vs stale generation); reentrancy guard verified.
- 6 new scheduler edge tests.

### Tests and DX — task-11
- 100 C# tests / 19 files (Stage 1 baseline 72 + 28 Stage 2), including direct `PostDispatchTruncated` depth tests, real Greenfield ingress ON/OFF tests, world-authority tests, C# differential runner, and `SLForge.Testing` virtual-clock/scheduler scaffold (3 tests).
- Audit fixed a discovery trap: 10 bridge test methods had been static and were skipped by the reflection runner; all 100 are now public instance methods on non-static classes.
- `TESTING.md`, `slforge/nextgen/README.md`; `SLForge.Testing` is a member of the solution (four projects total).

### Independent review — task-12
- `BUILD-SEQUENCE.md` exact Stage 2 Windows/Linux commands; `reviews/INDEPENDENT-REVIEW.md` §7; `ACCEPTANCE.md` rows R25–R36.
- stage2-01..04 closed; no open HIGH/CRITICAL. LOW: native legacy witness should run with `SLFORGE_NEXTGEN_BEFORE_DAMAGE` unset (stage2-05); optional static guard against static `[Test]` classes (stage2-07).
- Stage2-06 resolved by the lead: `BUILD-QUEUE.md` refreshed.

## Changed existing paths (inside this worktree only)

- `slforge/greenfield/SLForge.Host.Game/Hosting/GameHost.cs`, `Events/GameNotifications.cs`, `Events/Player/PlayerNotifications.cs`, `SLForge.Host.Game.csproj` — opt-in bridge wiring and test visibility.
- `slforge/nextgen/SLForge.NextGen.sln` — added `SLForge.Testing`.
- Generated contract files (`events.v3.json`, golden snapshot, C# and Rust generated views) — dry-fire public-name resolution.
- Stage 1 Rust runtime files — semantic parity fixes.
- Shared tests `ContractParityTests.cs` (dry-fire regression), `DeferredSchedulerTests.cs` / `LifecycleTests.cs` (scheduler tests), `SLForge.NextGen.Tests.csproj` (references).
- No changes outside this worktree; Sem's working tree untouched.

## Static evidence (actually executed at the final tree)

| Check | Result |
|---|---|
| `python tools/slforge-nextgen/validate_contracts.py` | PASS — 334 checks, 0 failures, 0 warnings |
| `python tools/slforge-nextgen/contract_identity_gate.py --self-test` | PASS — strict identity, 13/13 negative drift mutations rejected |
| `python tools/slforge-nextgen/generate_contracts.py --check` | PASS — outputs current |
| `powershell -NoProfile -ExecutionPolicy Bypass -File tools/slforge-nextgen/validate.ps1` | PASS — 27 passed, 0 warnings, 0 failed; 100 tests / 19 files; 16/16 markers |
| Review checks (Agent 6) | stage2-01..04 closed; ABI/wire files SHA-identical to `f826636f`; no open HIGH/CRITICAL |

These prove identity, consistency and static hygiene only. They do **not** prove compilation or runtime behaviour.

## PENDING (not run, must not be reported as passed)

- Q-02 `dotnet build` of `SLForge.NextGen.sln` (four projects; Host.Game chain; may need restore).
- Q-03 C# test harness — expected 100 tests / 19 files.
- Q-04 `cargo test` — 12 damage-slice + 2 differential tests.
- Native ON end-to-end evidence (no production NextGen handler host; no native post hook).
- Q-06 final acceptance after those results.

Commands, acceptance criteria and resource rules: `BUILD-QUEUE.md` and `BUILD-SEQUENCE.md`. No game/server was started; no other process was stopped.

## Acceptance position

Independent review accepts the Stage 2 **design and static audit**, with runtime correctness and final acceptance **NOT ACCEPTED** pending Q-02..Q-04. Keep the NextGen bridge flag OFF in production until a production handler host is wired; the native legacy witness must not have it set.
