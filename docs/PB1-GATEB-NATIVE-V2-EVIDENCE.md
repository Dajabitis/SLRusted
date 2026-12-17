# Gate B V2: observed blends and idle-clock boundary

The diagnostic wrote a complete native trace before the owned 180 s timeout.
The process did **not** exit naturally; this is a raw-frame analysis, not a
passing runtime gate. No second capture and no runtime collider change.

- Raw: `D:/SLRusted-GateB-Native-Oracle-V2-7535f211-01/runtime/out/gate-b-animation-v2.json`
  (2,004,928 B), SHA-256 `e49e910d22dc8d563554612add4c7794db7e6793f94d0ab6b02d5d55a9242fa4`.
- In the same private directory, `receipts/native-capture.events.jsonl`:
  `0cb20dba43beaebeed1b2796f875738e513183f92e256faa7f433ffb6f1d9e39`;
  `receipts/v2-phase-analysis.json`:
  `469da020a7e12fafb54a74a3b01399a5d4c62cb5271fdf42bf260a3aba7c1737`.
- Runtime: PB1 `15.0.0-public-beta-1-0b66881b`, Unity `6000.4.11f1`, seed 12345,
  Gate B net id 584. Loaded probe/game/Animator MVIDs match the pinned
  staged files; all 328 pinned runtime files and original V1 matched after
  timeout. The capture started in the checked zero-capability AppContainer.

1. **Observed pose.** The 974 records are consecutive by sample index and
   Unity frame (898–1871); both trips reached Ready. The observer saw the
   disabled Animator in Fixed mode at LateUpdate, outside a fixed step.
   Bridge_safety was enabled and solid in all rows. The live Trim local
   transform is constant: [0, -0.81, 2.89] m, X rotation -90°, unit scale.
   This confirms the sampled local hierarchy, not query/Rapier contact.
2. **Weighted frames.** Sampling each authored clip at its own observed
   normalized phase and combining by the measured incoming clip weight fits
   all 21 observed blends: up to 0.0000066° angular error. With this profile
   the normalized chord and spherical arc models both fit; there is no
   basis for picking one. The Platform dominant-only model misses up to
   0.12323°. The 953 direct samples are separate; none of these numbers
   comes from running the Rust fixture.
3. **Clock change.** The first ride has 833 rows, including 15 Entrance
   Depart → Moving Loop and 4 Moving Loop → Surface Arrive blend rows.
   Return has 141 rows. Its Unity log line 28118 records entry to idle
   mode. At consecutive frames 1857→1858, still MovingAway, the observed
   fixed delta changes from ~0.020 to ~0.0002 s. The following 13 consecutive
   frames have ~1 s NetworkTime gaps; over the whole return, NetworkTime
   advances 15.117 s but sampled fixed time advances 2.172 s. The last two
   frames show Surface Depart → Entrance Arrive directly. At Ready the
   incoming weight is still ~0.128. The frame/sample streams are complete
   at the observer's cadence; do not treat this as the normal reverse
   blend or infer a lost serializer row.

The exact PB1 assembly shows two clock domains: ElevatorChamber advances
the sequence using its sequence stopwatch; DiagonalCargoElevatorChamber
sets animator state inputs and reloads the step budget on a sequence
change, then manually advances the disabled Animator by Unity's
fixedDeltaTime in FixedUpdate. IdleMode sets timeScale to 0.01 and scales
fixedDeltaTime with it. The probe only requests the normal destination
and reads pose/state; it does not set Animator values or clocks. The
observed Surface Depart phase does not reach the authored ~0.881
departure-to-loop exit before the arrival transition. Process timeout
alone does not explain that clock discontinuity.

`gate_b_v2_observed_blends_fit_both_quaternion_hypotheses` is a test-only,
ignored, **unbuilt and unrun** regression. Point SLRUSTED_GATE_B_ANIMATION_PROFILE
at the previously pinned Animator profile and SLRUSTED_GATE_B_ANIMATION_V2_TRACE
at the private V2 trace. It checks both candidates on the observed rows
using the two phases and measured weight, and explicitly tests the cadence
change and insufficient return. No capture, animation playback or collider
update happens in the fixture.

The next discriminating capture is one complete non-idle reverse ride in a
fresh, otherwise identical isolated Native PB1 instance. Confirm the idle
state throughout, retain the native step budget / every actual manual
advance and timestamp, and observe transforms immediately after the
authoritative fixed-step update if an ordinary supported observation point
is available. Do not equate LateUpdate/fixedTime stamps with such a witness.
Require both expected reverse transitions and stock support/barrier behavior
throughout before any active collider path is considered verified.
