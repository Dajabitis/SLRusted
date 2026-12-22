# Local observations #42/#54 (private source candidate)

Exact parent `d00e8544c6934cb209c6c3f1f0e0c9559ea4b992` (source 560). Only `LandlineUsed` at +560 and `SpectatingTargetChanged` at +568, complete 576; cold `SLFORGE_PRIVATE_LOCAL_OBSERVATIONS_POST=1`, off by default. Rust must verify both pointers and complete advertisement before attachment; requested unsupported provider shuts the started owner down and emits an explicit unsupported-prefix diagnostic. No previous slot, Services, Commands, SDK, Named layout/callback, or default switch. No live resolver, authority changes, event mutation, producer or Session scheduling changes. Callback detachment remains on the existing owner path; dispatch is typed with the existing isolated, ordered and lazily materialized mechanism.

`LandlineUsedPostV1` is 32B/alignment 8: common actor 24B, raw phone u32, closed state i32 0..5. Real manual and SCP-079 phone producers queue after the committed phone change; do not infer playback, previous state, timers, or additional camera behavior. `SpectatingTargetChangedPostV1` is 64B/alignment 8: observer 24B, raw prior/new u32, then two (connection i32, player i32, incarnation u64) tuples in new/previous order. Raw IDs remain even when corresponding identity is cleared by native disconnect; absence is `(-1,0,0)` independent of raw ID. A nonnegative connection with zero NetId/incarnation is valid passive data in Named and is preserved, not re-resolved or treated as authority. Retain the actual owner/scope semantics of all existing resolver APIs unchanged. Neither projection nor decode invents automatic-reset events, deduplicates raw pairs, re-resolves actors, or widens SDK capability.

## Exact future acceptance, one fresh process per arm

Force approved canonical PB1/locked build artifacts, exact `Host.Game`, `SLForge.InProcess` and SDK2 plus exact witness per process. Both existing witness projects intentionally use `LocalObservationNamedWitness.dll` and an `IdleObservationProbe` name. Build separately to different output directories and pin distinct PE hashes under separate route roots; stage only the intended witness DLL and matching sidecar renamed `plugin.json` under that ID. Do not mix the two packages, reuse a DLL because its basename matches, or put another SDK beside the witness. Clean inherited feature knobs; preserve stdout/stderr, exact argv/env/fixture/PID, trusted guard/timeout/exit/release and the actual managed witness log. Inputs `SLFORGE_PUBLIC_API_FIXTURE`, `SLFORGE_GAMEPLAY_HOST`, `SLFORGE_NETHOST`, `SLRUSTED_STRICT_FIXTURES=1`, exact `SLRUSTED_TEST_DATA`, `SLFORGE_LOCAL_OBSERVATIONS_CASE`, absolute nonexistent `SLFORGE_LOCAL_OBSERVATIONS_LOG` in each root.

| Case | Backend | Local flag | Per-route manifest |
|---|---|---|---|
| `active` | Named | unset | active |
| `idle` | Named | unset | idle |
| `green` | Greenfield GameHost | `1` | active |
| `green-idle` | Greenfield GameHost | `1` | idle |
| `green-off` | Greenfield GameHost | unset | active |

Use `--exact --ignored --nocapture --test-threads=1` after each existing selector below; historical function/module names stay stable. Terminal `LOCAL_<arm>_PASS case=... native=... managed=...` from observed reports, one libtest PASS/0 exit, exact streamed phase & native rows and C# trace. Managed count equals per-route C# charge, zero for idle/green-idle/green-off, and is not a total Rust->C# crossing count.

| Module / selector | Arm | Native / active managed | Limitation |
|---|---|---|---|
| `landline_named_fixture::installed_named_landline_delivers_only_state_changes_after_commit` | `LANDLINE_POST` | 3 / 2 | stock manual phone interaction, not original-client QA |
| `landline_named_fixture::installed_named_scp079_landline_publishes_only_committed_phone_changes` | `LANDLINE_079` | 4 / 3 | phone action with prepared camera context; not actual camera switch QA |
| `spectating_named_fixture::installed_named_spectating_delivers_accepted_selection_after_view_commit` | `SPECTATING_POST` | 4 / 3 | real Session selection/readiness/object, not original-client HUD |
| `spectating_named_fixture::installed_named_spectating_detaches_reconnected_target_before_drain` | `SPECTATING_RECONNECT` | 3 / 3 | disambiguates stale raw id / lost optional identity before drain, separate from retired positive case |

For older-provider controls use fresh compiled 576 native libtest and a genuinely exact, separately verified d00e8544 560 GameHost closure loaded with its own SDK2. Confirm its actual width and slot bitmap with previous flags and caller-owned canary on the old assembly; an older 544 / 528 artifact or current 576 host with local flag off is not real old-560 proof. Both `landline_named_fixture::installed_old_560_local_observations_gate` arms set `SLFORGE_PRIVATE_THROWN_GRENADE_POST=1`, use the exact landline active witness, and differ only in the local flag (`old-on` requested `1`, `old-off` unset). Old-on must uniquely log `private Greenfield local observations post requested but its full event prefix is unsupported`, no startup/fallback, actual Stop ACK, and exactly `enable\ndisable\n`. Old-off must actually start Greenfield and ACK explicit stop with the same trace; actual legacy route delivery remains a separate d00 fixture. Scorers require a unique real process outcome and actual previously offered width before credit. These are native-negotiation controls, not support promises for old plugins. The stand-alone managed contracts test current 576/emulated lower-prefix canaries and valid retired callbacks only.

Status: structural Python and generator checks can be run locally; compiled Rust/.NET, stock paired Windows/Linux, and actual old 560 custody/runtime results require a fresh authorized slot. No route acceptance, performance, online auth, public publication, original client, prefab system or Named removal follows from source.
