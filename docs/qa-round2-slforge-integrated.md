# QA Round 2 and SLForge Stage 1 integration

Integration branch: `integration/qa-round2-slforge`. Base: `19890ffdd3e12c1f46bec34824c361096a206e85`.
The source worktrees were clean and their heads matched the requested revisions. The merge
commits, in order, are `707d132` (Physics), `a87dd81` (Network), `1dcbf5d` (Gameplay), and
`0e79bba` (SLForge, sanitized history). The integration was prepared in `D:/SLRusted-new-main`; `origin/main` was fetched and remained
`2b0d15a`, an ancestor of the QA base. No merge to main was performed.

The three QA heads share the base above. SLForge has an unrelated Git root: the QA base was an
independent snapshot. For the three-way merge, the preceding SLForge integration snapshot
`1ba09620ebebd5ba641bd8b994e0e6e4887ea7ed` was used as a provisional comparison base. A temporary
local Git replacement made that comparison possible, and was removed immediately after the merge.
The comparison base is not a claim of actual ancestry. The original SLForge history contained
locally generated game vectors (`mirror_vectors.json` and `game_auth_vectors.json`). With the
owner's approval, these paths were removed from all 378 SLForge commits in an isolated copy,
retaining commit structure, authors and messages but changing their hashes. The original SLForge
HEAD `7c2483351c2a57dfc0aee5d310916f5d2e358826` maps to sanitized HEAD
`87c30b94e9d8491603dea2fd7fbf0c8b46836663`; the SLForge merge and its descendants were recreated
with the same trees. The complete [original-to-sanitized commit map](slforge-sanitized-commit-map.txt)
records all 378 commit mappings. Original source repositories and their commit objects were not changed.

The Network README conflict combined the fixed small-radius cast with the still-open SCP-018
caller radius clamp. SLForge's README conflict was reconciled with the current in-process runtime;
its historical verification is not treated as evidence for this build. Both independently added
night smoke reports were retained. The two incompatible smoke runners were kept under distinct
names: `server-smoke.ps1` and `slforge-server-smoke.ps1`. The latter accepts a plugin directory
for `load` separately from the plugin ID used by `reload` and `unload`.

## Integration observations

- The positive-radius sphere sweep and 0.049 m regression remain. SCP-018 prediction skips
  free-flight points, but its caller still clamps the cast radius to 0.05 m and does not implement
  `_lastSafeOrigin`. Animated geometry interaction and sound require client verification.
- Movement yaw uses the received waypoint; motor diagnostics and damage-hitbox isolation remain.
  Animator/IK pose fidelity and the OH-58D trigger need client verification. Elevator regression
  coverage remains in the workspace.
- Tesla uses the native behaviour-reference payload and validates gate, component and player
  position, and damage is applied to the sender rather than a client-selected victim. Like
  the 14.2.9 `TeslaGateController.ServerReceiveMessage`, it does not require an active burst:
  a forged hit near a gate can damage the sender. Its Unity client crash is not yet confirmed fixed. Decontamination restart/watchdog
  and Tutorial diagnostics were retained; Tutorial was not reproduced.
- SLForge adds an in-process CLR, direct ABI, plugin lifecycle, managed and Rust services and
  the single `Session::deal_damage` event hook. `REENTRANT_EVENT_ONLY` remains in place. Stage 1
  is experimental and is not production-complete. Historical branch smoke and fixture events do
  not establish actual gameplay operations on this build.

## Asset regeneration

The installed 14.2.9 dedicated server at `C:/Program Files (x86)/Steam/steamapps/common/SCP Secret
Laboratory Dedicated Server/SCPSL_Data` was verified via `GameCore.Version`. The extractor now
reads the compiled AnimatorController constants as well as editor-style fields. Run with Python
`-I` and UnityPy/TypeTreeGeneratorAPI installed:

```powershell
tools/asset-extract/.venv/Scripts/python -I tools/asset-extract/extract.py '<SCPSL_Data>' data/world colliders
```

This target regenerates `mapgen.json`, `elevators.json`, `colliders.json` and `chopper.json`.
It produced 15,561 colliders in 242 prefabs, 333 meshes, two terrains, zero unreadable colliders
and three helicopter clips. Generated game data stays ignored and must be regenerated locally.
The source ControllerConstant transitions match the previously documented controller values.

## Client QA still required

- Tesla hit/crash and CASSIE termination override.
- Tutorial transitions: capture `role_trace` when reproduced.
- Animator/IK hitbox pose and rotating waypoint yaw; motor corrections without threshold changes.
- OH-58D motion, collider activation, wave trigger, late join and round restart.
- SCP-018 audio, trajectory, damage and moving elevator doors; Nuke/Cargo/Gates elevators.

## Verification

See final integration status below. Previous branch reports are preserved as historical evidence;
results from independent worktrees are not summed or presented as this workspace's results.

- `cargo fmt --all --check`: PASS.
- `cargo clippy --workspace --all-targets --jobs 1 -- -D warnings`: PASS.
- `RUST_TEST_NOCAPTURE=1 cargo test --workspace --no-fail-fast --jobs 1 -- --test-threads=1`:
  PASS (175 test/doc-test result groups, 1,399 passed, 0 failed, 1 ignored). The ignored test is
  `live_central_server_token_key`, which contacts the Central Server. These counts include tests
  that returned early: the captured output contains 37 conditional-skip messages. They cover the
  unavailable game-generated Mirror/auth vectors and LiteNetLib harness, oracle map/spawn/item/
  hitbox captures, a local protocol recording, the optional `SLRUSTED_TEST_DATA`, and three
  managed-host fixtures without SLForge environment variables. Some messages can be printed more
  than once; 37 is a message count, not a distinct-test count. The managed fixture cases were run
  separately by `run-inprocess.ps1`. See `target/qa-round2-workspace-final.log` locally.
  No timing-test failure was observed in this run.
- `cargo build --release -p slrusted --jobs 1`: PASS, binary from this checkout.
- Extractor unit tests `test_chopper.py` (2) and `test_elevators_output.py` (1): PASS.
- Offline release-server smoke, SLForge disabled: PASS, isolated UDP port 24935, generated map,
  collision and Rapier worlds loaded, UDP preauthentication response, graceful quit, exit 0.
- Offline release-server smoke, SLForge enabled: PASS, isolated UDP port 57952. The real bot
  connected, joined and disconnected; the fixture observed all three player events. CLR was
  in-process with no child `dotnet`; reload/unload by ID `fixture` and load by directory `plugin`
  succeeded; plugin disabled on shutdown, exit 0. This does not verify an actual damage event.
- `slforge/tests/run-inprocess.ps1`: PASS with the installed .NET 8 nethost; four tests,
  including fixture `BeforeDamage` modification, cancellation and invalid-value handling. These
  are event-bus fixtures, not an actual game damage operation.
- `slforge/tests/run-unified.ps1`: PASS against the integrated release binary. The example module
  and plugin exercise C# → Rust service calls and C# → Rust → C# managed ABI dispatch, then
  unload in dependency order. Release managed projects and generated SDK built successfully.
- A second real-server fixture smoke checked player and object handles after a disconnect and
  subsequent connection; both old handles were rejected. Its first attempt failed because the bot
  reconnected inside the server's IP rate limit; the revised scenario waits four seconds and passed.
  This is not exhaustive coverage of handle generations or every object lifecycle.

The integrated module smoke used UDP port 57846. Both server smoke modes used the release binary
at `D:/SLRusted-new-main/target/release/slrusted.exe` and separate generated configurations and
application directories. The in-process script tests the CLR host library and FFI benchmark; it
does not launch a server binary. The unified script was passed the release binary explicitly.

An initial standalone Weather.Module build in the staging checkout failed because the generated
Counter SDK was absent. The prescribed unified script generated that SDK first and all managed
Release builds subsequently passed. Callback cleanup is covered by EventBus group-unsubscribe
unit tests, plugin lifecycle checks, and the example's explicit unsubscribe on disable; this does
not prove every possible plugin's callbacks are cleaned up. Real gameplay `BeforeDamage` still
requires an actual gameplay scenario.

The QA source commits are Physics `863188a`, `96fbf70`, `2b82f6a`, `9a6c90b`; Network
`840ea26`, `2bdbaf2`; Gameplay `ff96904`, `3d6c467`. Important original SLForge commits map as
`40a0401` → `5780bef`, `f4de273` → `a9fc43b`, `0e43e3e` → `b5f2b9a`,
`01d3459` → `dcecbba`, and `7c24833` → `87c30b9`. The complete mapping is linked above.
The final verification ran on code commit `7b7b7ac`; the subsequent reporting commit changes only
documentation and the mapping file.
