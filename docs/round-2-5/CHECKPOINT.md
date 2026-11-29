# Round 2.5 checkpoint

Branch `integration/round-2-5` started at `0206a1dcf27df69316c9e9255ebc9d48ea97aedd`.
That branch is preserved as the Round 2 control. Round 1.5 control is
`8543b9b3852277b30321ed0a0b20803c8413e80c`.

## Completed implementation

- `d4a0000831185aeb24e087714d70af11da7a19ec` corrects active deadline drift
  in `sl-game/src/idle.rs`, limits the retained serialized payloads in `sl-net/src/world.rs`
  and `mirror-proto/src/component.rs`, and removes timeout polling from the external scoped
  wait in `sl-worker-pool/src/runtime.rs`. The idle gate and elapsed simulation time are preserved.
- The gameplay preparation commit adds `sl-game/src/fpc.rs`, `resources.rs`,
  `session.rs` and `session/hitreg.rs` paths for independent recipient packet encoding
  and captured-pose classification. Only disjoint inputs and result buffers enter the shared pool.
  The owner maintains history, restores order before emitting or applying results, and completes
  jobs left pending by dispatch. Collision movement, damage and managed callbacks remain on owner.
- `slrusted/src/tick_runtime.rs` reuses scheduler requests, uses direct indexed admission,
  pre-sizes chunks from current quota, and avoids offload when fewer than two chunks are eligible.
  `sl-config` exposes startup overrides. `tools/calibrate-runtime.py` validates work across
  worker counts, checks tails, and writes a new TOML fragment. It makes no live policy changes.

## Evidence and blockers

The old active game timer reset its phase from the actual poll time. Virtual tests show the
new active gate reaches 60, 100 and 128 Hz on 1 ms polls, and does not burst after a stall.
The round-2 five-second samples ended before true IdleMode. Collider counts also varied
within the same seed. The earlier 29.4% CPU difference does not isolate a cause.

Targeted checks have passed for the worker pool, Mirror, config, gameplay and server unit
tests. No official client has been started. Independent physics parity, Rapier shared-pool
lifetime and Spawn/TargetRpc cross-channel publication are still open.

## Next

Measure the separate release binaries on identical synthetic workloads in a quiet window.
Then compare phase timing, mixed-workload counters and worker crossover before changing the
default. Keep the audited adaptive revision `05f9667` outside live dispatch until the stable
fallback and borrowed-pool accounting are proven.
