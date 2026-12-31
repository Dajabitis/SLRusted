# PB1 Gate B: native clip sampling boundary

The raw, unmodified Dedicated trace is under the private local path
D:/SLRusted-GateB-Native-Oracle-20261217/out/gate-b-animation-v1.json.
SHA-256: 44281f52f0ed1ae616fe0d0a9400b196fc5f223e3276654dd06290001e2046db.
The trace emits game 15.0.0-public-beta-1-0b66881b, Unity 6000.4.11f1,
seed 12345, chamber net id 584, fixed delta 0.0199999921 s. It contains
consecutive frames 894 through 2560: 834 to Entrance (destination 0), 833
back to Surface (destination 1), including Ready at the end of each ride.
The recorded Bridge_safety collider is enabled and non-trigger in all
1,667 frames. These are native transforms, not a rider/capsule or client
collision test. The two trips were driven by the existing Dedicated probe.

The matching standalone extracted Cargo Elevator Animator profile is
D:/SLRusted-Alpha5-PB1-QA-Fixes-artifacts-20261217/gate-b-animator-recheck.json,
SHA-256 e2d7a8610727f560a1dee7b3bdbcd3e88eef157d50d54c6339d27d5db7b1a328.
Current on-disk Dedicated SCPSL.exe, UnityPlayer.dll and Northwood.SCPSL.dll
match the previously pinned 15.0 PB1 installation; the trace's emitted
version is the runtime witness. The trace does not emit a loaded probe DLL
digest, so a nearby DLL timestamp/hash is not used as proof of that identity.

A read-only numeric analysis of the already recorded JSON used the last key
per channel at clip time, cubic Horner evaluation and Unity Z-X-Y rotation.
On all 1,627 frames that explicitly had one clip with weight 1 and no
transition, max unsigned quaternion-angle errors were 0.0000113 degrees
for Platform and 0.0000294 degrees for Safety Rotation Axis. This analysis
was not a Rust execution or a collision simulation. The Rust sampler and
pinned ignored fixture are test-gated and have NOT been built or run.
The fixture is passed through SLRUSTED_GATE_B_ANIMATION_PROFILE and
SLRUSTED_GATE_B_ANIMATION_TRACE only on a future authorized run. It refuses
an altered input; neither original export nor game asset is copied to Git.

## Inputs still needed to drive collisions

- The 40 transition frames are intentionally excluded: two clip names and
  weights are captured but only the **current** normalized time. Capture
  next state/hash/normalized time and actual Animator update/transition
  phase to verify separately how the 0.25 s departure-to-loop and 0.05 s
  arrival blends are sampled. Do not drive the collider with only the
  dominant clip, nor derive the next phase from the current clip's time.
- The current export has Platform, Safety Rotation Axis and Bridge_safety
  local transforms, but not their outer Trim_Elevator_GateB parent. Its
  static body-relative transform can be recovered exactly from the
  authored main Platform mesh affine and inverse authored Platform local
  TRS, or exported explicitly with that same authored result. The raw
  pose trace only estimates it (translation near [0,-0.81,2.89], X turn
  near -90 degrees; inferred origin spread under 23 micrometres). Do not
  add that rounded estimate as an authority. The matching private
  world/colliders.json SHA is
  41bf6cc6d20e15d08431c27f1c880b45d43ef91afafa880e9fc4a3749bf28c7b
- For each admitted rigid animated ancestor, compute the body-local
  delta T_animated * inverse(T_authored), with the Trim parent composed
  once. Match the exact Platform descendant prefix and let the more
  specific Safety axis override descendants such as Bridge_safety.
  The private collider export has 43 Platform descendants (42 default
  layer, one layer 16), all non-trigger; admission must still preserve
  the existing physics layer rules. Gate B's legacy door_panels is
  empty. Register the affected exact descendants in the moving body's
  own collider group via register_body_affine_panels, then use
  set_body_panel_affines after its root pose; do not touch any other
  chamber or double-apply the door progress path.
- These observer rows occur after Animator frames, not authoritative
  physics substeps. The Native Animator clock/update order, shaft
  relocation and fixed-sample ordering must be verified before wiring the
  mover for both query and Rapier. Verify support, Bridge blocking and
  rider continuity on both directions with the real gate before any QA
  release claim. No playback or collider behavior is enabled by this slice.
