# SLForge NextGen — Build & Test Queue (Stage 3, executed)

Stage 3 status (2026-12-23): Q-01..Q-05 executed; Q-02..Q-04 on Windows and
Linux, Q-05 on Windows only. Independent Q-06 returned PASS for the bounded
Q-01..Q-05 scope. Q-05 is a **witness-only** native ON observation: the fixture
registers a NextGen handler through a test-only reflection seam; supported
production plugin-facing NextGen registration does not exist, and Linux Q-05 was
not run. One heavy job ran at a time; the game client was not launched, the
server stayed loopback-only, Central was disabled, and no push/merge/tag/public
release was performed.

Authoritative commands, labels and stop conditions: `BUILD-SEQUENCE.md`.
Evidence: `D:\SLRusted-Coordination\SLForge-Acceptance-2026-12-23\stage3-windows\`.
Acceptance record: `ACCEPTANCE.md`.

## Q-01 — Static identity and hygiene — PASS (Windows)

```powershell
python -I -B tools/slforge-nextgen/validate_contracts.py
python -I -B tools/slforge-nextgen/contract_identity_gate.py --self-test
python -I -B tools/slforge-nextgen/generate_contracts.py --check
powershell -NoProfile -ExecutionPolicy Bypass -File tools/slforge-nextgen/validate.ps1
```

Re-run at the final tree after the Q-05 files landed. Logs:
`q01-contracts-final.log` (336 checks, 0 failures, 0 warnings; PASS),
`q01-identity-final.log` (strict identity PASS; 16/16 negative drift mutations
rejected), `q01-generator-final.log` (up-to-date),
`q01-validate-final.log` (29 passed, 0 warnings, 0 failed; 141 `[Test]` in 22
test-bearing files of 26 C# files, 15 Rust tests, 26 fixtures). Static only; it
does not prove compilation or runtime behavior.

## Q-02 — C# build — PASS (Windows + Linux)

```powershell
dotnet build slforge/nextgen/SLForge.NextGen.sln -c Release
dotnet build slforge/greenfield/SLForge.Host.Game/SLForge.Host.Game.csproj -c Release
```

Both the four-project NextGen solution and Host.Game build with **0 warnings and
0 errors** on both OSes. Evidence: `q02-solution-build.log`, `q02-host-build.log`,
`q02-linux-solution-build.log`, `q02-linux-host-build.log`. Host.Game transitively
builds Loader, Packages and SDK; the Tests closure was included in Q-02.

## Q-03 — C# tests — PASS (Windows + Linux)

```powershell
dotnet run --project slforge/nextgen/SLForge.NextGen.Tests/SLForge.NextGen.Tests.csproj -c Release --no-build
```

Both runs: exit 0, `TOTAL: 141 ... PASSED: 141 ... FAILED: 0 ... (status: PASS)`,
`ACCOUNTING: discovered=141 executed=141 passed=141 failed=0 skipped=0
(accounting: OK)`. The 141 `--list` labels equal the 141 PASS labels; no skip or
failure markers. Evidence: `q03-tests.log`, `q03-linux-tests.log`,
`q03-discovery-list.log`. The seven Host E2E tests exercise the managed boundary
with a simulated native commit; they are not native game-state evidence.

## Q-04 — Rust contract/runtime tests — PASS (Windows + Linux)

```powershell
cargo test --locked -p slforge-nextgen-contracts
cargo test --locked -p slforge-nextgen-runtime
cargo test -p sl-plugin-api damage_id_correlates_pre_and_post_commit_events
cargo test -p sl-game --test custom_items after_damage_is_emitted_once_for_accepted_commits_with_the_pre_id
```

- `slforge-nextgen-contracts`: compiles and runs 0 tests (expected).
- `slforge-nextgen-runtime`: **15 passed** (12 `damage_slice` + 3 `differential`),
  0 failed, 0 ignored, over the 26 fixtures.
- Focused native checks: `sl-plugin-api` 1/1 and `custom_items` 1/1 on both OSes.
  The Windows strict run (`q04-custom-items-strict.log`) records
  `SLRUSTED_TEST_DATA=<ordinary-green data>` and `SLRUSTED_STRICT_FIXTURES=1`;
  Linux used its strict wrapper. A fixture-absent vacuous pass is not counted.

Evidence: `q04-runtime.log`, `q04-linux-runtime.log`, `q04-contracts.log`,
`q04-linux-contracts.log`, `q04-plugin-api.log`, `q04-linux-plugin-api.log`,
`q04-custom-items-strict.log`, `q04-linux-custom-items.log`, plus version metadata
in `environment-windows.log` / `environment-linux.log`. (`q04-lockprobe.log` is
metadata, not a test receipt; `--locked` runs carry the lock evidence.)

## Q-05 — Native host-bridge witness — PASS, WITNESS-ONLY (Windows)

Windows-only. `verify_nextgen_native_on.py` pinned the host, fixture and manifest
hashes and ran the ignored test. Evidence: `q05-verify.log`
(`PASS: Q-05 native ON witness (witness-only registration; not production
registration)`), `q05-run-1/summary.json`, `q05-run-1/q05/stdout.log`.

Result: `offer_bytes=688`; native health 100→95; NextGen pre handler 10→8;
authentic legacy loop 8→5; one correlated AfterDamage post (original 10,
applied 5, revision 1); managed markers `ready`→`pre`→`legacy`→`post`, one commit.
The handler was registered through a reflection seam in the witness; this does
not demonstrate production plugin registration, `.sfpkg` loading, multi-plugin
behavior, a game client, or Linux native execution.

## Q-06 — Independent review and acceptance — PASS (bounded)

Agent 6 independently audited the frozen tree and evidence, re-ran the four Q-01
checks, and returned **PASS / ACCEPT for the bounded Stage 3 Q-01..Q-05 scope**.
No code or test defect blocked acceptance. Reviewer follow-ups (fresh Q-01 logs,
Windows strict fixture provenance, tool/OS metadata, documentation correction)
are closed in `ACCEPTANCE.md` and the evidence directory. The reviewer did not
run heavy `dotnet`/`cargo` gates in the final audit.

## Not verified / out of scope

- **Linux Q-05** — NOT RUN (native witness harness is Windows-only).
- **Production plugin-facing NextGen registration** — NOT AVAILABLE; Q-05 is
  witness-only. Keep `SLFORGE_NEXTGEN_BEFORE_DAMAGE` OFF outside controlled tests.
- Multi-plugin native ON, full workspace test suite, game client launch, server
  integration, public release and Benchmark Suite — NOT RUN.
- Only `BeforeDamage` and `AfterDamage` are executable; 680 identities remain
  catalog-only. Non-damage acceptance criteria remain not execution-verified.
- The native fixture-backed focused checks are not a second ON witness and do not
  replace Q-05.
