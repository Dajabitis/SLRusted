# Round 3 · P1d — Rapier collision scaling and memory recovery

Worktree `D:/SLRusted-night/10-rapier-scaling`, branch `optimization/round3-rapier-scaling`.
Baseline HEAD `085c91c`. Measurements use `CARGO_TARGET_DIR=D:/SLRusted-night/target-rapier`,
release, i5-11400F (6C/12T), Windows 11. Times vary with other agents' builds on the same host;
ranges below cover repeated runs.

## 1. Root cause of the contact-pair count

- HE projectile (`ItemType 25`, `HegProjectile`, asset `427210814`) has **three primitive
  colliders**: one sphere (r ≈ 0.11) and two capsules, all layer 20 `Grenade`.
- The extracted 14.2.9 matrix has `Grenade × Grenade = true` (also Default, Door, Glass, CCTV,
  Fence; Player/Hitbox/Pickup layers are excluded). Grenade-on-grenade contact is original
  behaviour, not a layer bug.
- N bodies × 3 colliders coincident in one point produce every broad-phase pair:
  `C(3N,2)` tracked pairs and `9·C(N,2)` cross-body active pairs. For N=500 that is
  **1 124 250 / 1 122 750**, exactly the audit numbers. Measured: 100 → 44 550,
  250 → 280 125, 500 → 1 122 750.

## 2. Why the first step costs tens of seconds

`physics_bench hybrid --dense-he 500 --steps 2`:

| | step 1 | step 2 |
|---|---|---|
| wall | 20.7–22.9 s | 3.0–5.6 s |
| collision | 17.7–19.7 s | 0.8–1.3 s |
| broad / narrow | 0.18–0.21 s / **17.5–19.5 s** | 0.17–0.32 s / 0.65–1.01 s |
| solver | 2.8–2.9 s | 1.6–2.6 s |
| CCD | 0 | 0 |
| per pair | ≈15.6–17.4 µs | ≈0.86 µs |

Manifold maths is cheap; the first step is dominated by building the persistent contact graph
and its allocations (edges, workspaces, solver buckets). Per-body scaling is superlinear:
100 → 279 ms, 250 → 3.25 s, 500 → ~21 s. CCD does not contribute (spawn velocity is zero in
the bench).

## 3. Retention and the cleanup fix

`Dynamics::remove` only removes bodies/colliders from the sets; Rapier drains
`ColliderSet::take_removed()` inside a pipeline pass. `advance` returns early when `items` is
empty, so a dead wave kept its graph forever:

- before the fix: 998 956 stale pairs, Rust live **5 217.8 MiB**, RSS **5 306 MiB**,
  the first `advance` did nothing (0.001 ms);
- fix: `removals_pending` marks removals; when `items` becomes empty, `NarrowPhase` and
  `PhysicsPipeline` (staged solver arenas) are replaced, the Rayon pool is re-attached for
  `rapier-parallel`, counters re-enabled. `IslandManager` is **kept** — bodies hold island
  indices that only Rapier invalidates; replacing it breaks kinematic elevator integration
  (test `grenade_detonates_before_during_after_the_shaft_change` failed by 0.64 m until the
  islands were left alone).
- after the fix: pairs **0**, Rust live **257.2 MiB**, RSS **270 MiB**. One-time cost:
  26.5 ms (100 bodies), 169 ms (250), 958 ms (500). A following wave of 100 bodies rebuilds
  44 550 pairs and steps normally (323 ms first step).

Collision-only flush was rejected: 403–1014 ms and it does not free the solver arenas.

## 4. Diagnostics and harness

- `Dynamics::contact_census` (bodies, colliders, tracked/active pairs),
  `Dynamics::step_profile` (Rapier stage timers; needs `physics-profiler`),
  `Dynamics::flush_pending_changes`.
- `physics_bench hybrid --dense-he N [--spread M] [--steps K] [--ccd 0] [--physics-mode par:N]`
  with the optional counting allocator (`--features profiling,physics-profiler`).
- Tests: releasing the graph after the last body, keeping it on partial removal, repeated
  spawn/remove waves without handle growth.

## 5. Remaining candidate (experimental, under approval)

Merging the three HE colliders into one compound collider per body removes 9× of the edges
(`124 750` for 500 bodies) and matches PhysX's actor/shape layout. It changes solver contact
ordering, so it needs trajectory/bounce/CCD/chain-detonation differential checks before it can
be considered. See the experimental commit and its section below.

## Reproduction

```sh
cargo build --release -p sl-game --example physics_bench --features profiling,physics-profiler
physics_bench.exe hybrid --dense-he 500 --steps 2
```
