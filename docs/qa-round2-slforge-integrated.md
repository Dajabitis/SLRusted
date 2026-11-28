# QA Round 2 and SLForge Stage 1 integration

Integration branch: `integration/qa-round2-slforge`. Base: `19890ffdd3e12c1f46bec34824c361096a206e85`.
The source worktrees were clean and their heads matched the requested revisions. The merge
commits, in order, are `707d132` (Physics), `a87dd81` (Network), `1dcbf5d` (Gameplay), and
`f909d8e` (SLForge). No push or merge to main was performed.

The three QA heads share the base above. SLForge has an unrelated Git root: the QA base was an
independent snapshot. For the three-way merge, the preceding SLForge integration snapshot
`1ba09620ebebd5ba641bd8b994e0e6e4887ea7ed` was used as a provisional comparison base. A temporary
local Git replacement made that comparison possible, and was removed immediately after the merge.
The merge commit records both real parents and preserves both histories; this comparison base is
not a claim of actual ancestry.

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
