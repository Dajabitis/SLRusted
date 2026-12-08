# Alpha 4 — SCP: Secret Laboratory 14.2.9

`0.1.0-alpha.4` is an unpublished Windows x86-64 client-QA candidate at 120 TPS.
It is the last planned Alpha 4 revision for 14.2.9; 15.0 Public Beta migration
is not part of this change. This is not a claim of full vanilla parity.

- Experimental Weapon Locker: native panel curves, moving colliders, and
  LockerWaypoint attachment. Owner previously accepted Jailbird and 3-X Particle
  Disruptor transport at 120 TPS. Original-client online late join on this
  candidate remains unverified; the server tests verify spawn/assignment/snapshot
  order. Offline late join and stale binding cleanup are still open.
- Ordinary pickups: corrected drop position and prefab rotation, free fall
  (max pre-contact error 0.028 mm), and one snapshot on sleep, silence while
  sleeping and an immediate update on wake. [Keycard first contact](alpha4-pickup-first-contact.md)
  still differs; saved Oracle maximums are 160.2 / 7.0 / 8.7 mm (keycard,
  COM-15, medkit). [Sleep step timing](alpha4-pickup-sleep.md) is not identical.
- SCP-018: local PhysX PGS compatibility before handoff includes tangential and
  angular impulse, verified on poster, PrisonChamber, and BoxCollider controls.
  Gameplay retains KeepTriangle, precise direction normalization, wider speed
  and impact-time arithmetic, and the validated reflection order (32/32 exact
  native outgoing velocities). Diagnostic sweeps and captured-state injection
  are not enabled in gameplay. [Oracle details](alpha4-scp018-sphere-cast.md).

| SCP-018 recording | Max position error before → after reflection (m) |
|---|---:|
| `alpha4-handoff-native/out-actual-cast` | 0.3014 → 0.3014 |
| `alpha4-handoff-native/out-exact` | 10.5570 → 10.5570 |
| `alpha4-handoff-native/out` | 0.3850 → 0.3850 |
| `alpha4-cast-native/out` | 6.7043 → 6.7043 |
| `native-contact/out-isolated` | 12.4076 → 12.4076 |
| `native-contact/out` | 10.4705 → 10.4705 |
| `native-contact/isolated/out-regression` | 12.3003 → 12.3003 |

All seven replay assertions passed without changing their tolerances; passing
is not continuous trajectory parity. The exact-state replay likewise remained
at 0.9291 m. Late sweep differences and the residual handoff-state mismatch are
recorded for 15.0, not worked around here.

## Validation and local package

- Reflection snapshot: 25 targeted SCP-018 tests, seven continuous replays,
  and strict targeted Clippy passed. Prior Oracle and targeted logs are retained
  under `AppData/development/pickup-parity/`.
- Retained validation: 110 physics tests, 16 strict ordinary-pickup integration
  tests, nine throwable integration tests and the dedicated pickup sleep/wake
  unit test passed. Four server-side locker/auth spawn-order checks passed.
  Strict Clippy for affected Rust packages and formatting checks passed.
- LiteNet: an existing harness exits with code 2 before either mode when
  `SL_MANAGED` is absent; this reproduces the missing port/verdict mechanism.
  With `SL_MANAGED` pointing to the local 14.2.9 Managed folder, both interop
  tests passed without a transport change. The old workspace log does not
  record its fixture environment; no new full-workspace pass is claimed.
- Windows local package: `AppData/development/alpha4-final-win120/`. Build and
  verification logs: `AppData/development/alpha4-final-validation/`. This uses
  locally generated game data; neither those data nor original assemblies are
  part of the Git checkpoint. The private SLForge preflight previously stopped
  at missing `SLFORGE_NETHOST`. Online startup and original-client acceptance
  are not covered by an offline smoke.

```powershell
Set-Location 'D:\SLRusted-alpha3\AppData\development\alpha4-final-win120'
.\slrusted.exe --config slrusted.toml -appdatapath AppData
```

Binds to `127.0.0.1:7777`; `online=true`, `refresh_keys=true`, `listing=false`,
`idle_mode_enabled=false`. See `SHA256SUMS.txt` in the local package.
