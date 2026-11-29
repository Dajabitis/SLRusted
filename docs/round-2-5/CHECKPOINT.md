# Round 2.5 checkpoint

Branch `integration/round-2-5` started at `0206a1dcf27df69316c9e9255ebc9d48ea97aedd`.
That branch is preserved as the Round 2 control. Round 1.5 control is
`8543b9b3852277b30321ed0a0b20803c8413e80c`.

Code HEAD: `cf0b993d7b9884e6674d482c33335a84f63934a4`. A documentation-only commit may
follow this revision. Use `git rev-parse HEAD` to resolve the checkout's current commit.

## Completed implementation

- `d4a0000831185aeb24e087714d70af11da7a19ec` corrects active deadline drift
  in `sl-game/src/idle.rs`, limits the retained serialized payloads in `sl-net/src/world.rs`
  and `mirror-proto/src/component.rs`, and removes timeout polling from the external scoped
  wait in `sl-worker-pool/src/runtime.rs`. The idle gate and elapsed simulation time are preserved.
- `b33db399d3b3bfb906dfec075f7d85b02b5ad568` adds `sl-game/src/fpc.rs`, `resources.rs`,
  `session.rs` and `session/hitreg.rs` paths for independent recipient packet encoding
  and captured-pose classification. Only disjoint inputs and result buffers enter the shared pool.
  The owner maintains history, restores order before emitting or applying results, and completes
  jobs left pending by dispatch. Collision movement, damage and managed callbacks remain on owner.
- `slrusted/src/tick_runtime.rs` reuses scheduler requests, uses direct indexed admission,
  pre-sizes chunks from current quota, and avoids offload when fewer than two chunks are eligible.
  `sl-config` exposes startup overrides. `tools/calibrate-runtime.py` validates work across
  worker counts, checks tails, and writes a new TOML fragment. It makes no live policy changes.

- `473de2b01fbb39bcdeb94bbe22bc0472c0e70ad2` defaults measured worker stages to
  owner execution unless explicitly enabled by the startup thresholds.
- `55d3578` and `476f7e5` prepare immutable motor-clearance and blast-occlusion
  queries in `sl-game/src/session/{movement,grenade_actions}.rs`. `60dcdf3` connects
  both stages to the real `Session` update and tracks dispatched batches separately in
  `slrusted/src/tick_runtime.rs`. Cached clearance results are checked again against
  the owner at each player's original update position. Blast effects and impulses
  retain their existing owner order.
- `60dcdf3` also wires the bounded Rapier pools from `slrusted/src/main.rs` through
  `sl-game/src/collision.rs` and `sl-physics/src/data.rs` into `Dynamics`. The
  experimental feature and `[runtime] rapier_workers` are opt-in. The same startup
  capacity limits the persistent Rapier workers and the Rust pool. The load decision
  uses the policy audited at `05f96679e3616d42a0716c31396d450c03b77d09` and selects
  the backend only. CCD, moving chambers and moving kinematics force the safe backend.
  `Dynamics::advance` retains the same fixed step, order and accumulator.

## Evidence and blockers

The old active game timer reset its phase from the actual poll time. Virtual tests show the
new active gate reaches 60, 100 and 128 Hz on 1 ms polls, and does not burst after a stall.
The repeat A/B did not reproduce the earlier idle CPU increase. Post-entry IdleMode also
runs within coarse CPU clock quantization and is documented separately. The 64/100-player
sequential tails improved and exact Mirror bytes matched. The 20-player tails and full-dirty
Mirror tails still need investigation. The movement packet worker variant executed real jobs and did not
beat the owner path. The packing calibration saved sequential mode. See [results](RESULTS.md).

Targeted checks have passed for the worker pool, Mirror, config, gameplay and server unit
tests. The opt-in physics suite passed 82 tests, including actual parallel steps and
bit-identical motion for 72 bodies before an immediate CCD fallback. The initial workspace
test ran while the physics files were being edited and its `sl-game` doctest observed
mixed revisions. Repeat the full run after the remaining integration. No official client
has been started.

## Next

Build `slrusted` and `runtime_session` with `profiling,rapier-parallel`. Run
`tools/round25-physics-bench.py` on the same host without competing builds. Compare total
fixed steps and wire bytes, then inspect separate profiling samples for Rapier and motor
cost. The motor and replication implementations in the isolated worktrees are in progress.
Integrate the full sweep cohort with input validation, then recheck it against owner execution.
General deferred Spawn publication needs explicit observer and RPC ordering across delivery
channels. Preserve immediate publication unless that ordering can be demonstrated.
