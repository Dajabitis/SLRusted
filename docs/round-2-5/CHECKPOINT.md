# Round 2.5 checkpoint

Branch `integration/round-2-5` starts at the preserved Round 2 checkpoint
`0206a1dcf27df69316c9e9255ebc9d48ea97aedd`. Round 1.5 control is
`8543b9b3852277b30321ed0a0b20803c8413e80c`.

The old active gameplay gate scheduled its next update from the actual poll time. A new
deadline-phase gate in `sl-game/src/idle.rs` absorbs ordinary polling jitter and still passes
actual elapsed simulation time to the original owner update. The old idle gate is retained.
Archived Round 2 CPU samples all ended before IdleMode and varied in collider counts within
the same map seed. They establish an empty-lobby CPU observation and leave its root cause open.

In progress: retained Mirror payloads, host worker barrier and admission overhead, scoped
movement packet encoding and locomotion classification, manual thresholds and offline
calibration. The owner retains motion histories, collision state and publication order.
Rapier and paced spawns remain gated on proving their executor and publication invariants.

Verified so far: targeted mirror-proto, sl-net and worker-pool tests passed on the local stage-1
changes. The branch has a matching local copy of the ignored Round 2 schema and world data.
Next: compile and test the live adapter and build an isolated release candidate before measuring
all three snapshots on the same input.
