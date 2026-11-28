# 08 — Gameplay Allocation & Memory Optimization

## Scope

Branch: `opt/night-08-gameplay-allocations`  
Base: `7956bc3`  
Task: reduce gameplay-side allocations/memory churn in `crates/sl-game` without changing gameplay semantics, network replication, physics, SLForge, or the global Session/World architecture.

## Исходная проблема

Static audit data pointed to repeated per-tick allocations in gameplay hot paths. The most explicit task target was `Session` rebuilding `firearm_contexts` as a fresh `HashMap<ConnectionId, OwnerContext>` every gameplay tick (`crates/sl-game/src/session.rs`, before this change around the firearm update block). Additional allocation churn existed in effect handling and inventory update scratch collections.

Relevant audit references:
- `docs/performance-audit/memory-profile.md` rank 7: `firearm_contexts` rebuild per gameplay tick.
- `docs/performance-audit/cpu-profile.md` cluster 1 notes temporary `Vec`/`HashMap` work inside the gameplay pipeline.

## Причина вычислительных затрат

- **Firearm contexts rebuild:** every tick allocated a new `HashMap`, inserted one `OwnerContext` per non-host connection, then dropped the map. The cost scales with player count and adds allocator churn in the main gameplay tick.
- **Inventory transmitting-radio set:** `Inventories::update_with_contexts` collected a fresh `HashSet<ConnectionId>` every tick to test radio speakers.
- **Effect tick collection:** `Effects::take_ticks` allocated a fresh `Vec` every tick; `Session::update_effect_ticks` consumed and dropped it.
- **Expired white-candy collection:** `Effects::advance` allocated a fresh `Vec<ConnectionId>` every tick for the rare `WhiteCandy` expiry hook.

These were allocation-churn costs, not algorithmic gameplay bugs. The fix is safe reuse of scratch containers with explicit clear/rebuild semantics.

## Изменённые файлы

- `crates/sl-game/src/session.rs`
- `crates/sl-game/src/session/firearms.rs`
- `crates/sl-game/src/inventory.rs`
- `crates/sl-game/src/effects.rs`
- `docs/night-optimization/08-gameplay-allocations.md`

## Реализованные оптимизации

### 1. Reusable firearm owner context scratch (`Session`)

- Added `Session::firearm_context_scratch: HashMap<ConnectionId, crate::firearms::OwnerContext>`.
- Added `Session::rebuild_firearm_context_scratch(&mut self, now: f64)` in `crates/sl-game/src/session/firearms.rs`.
- The helper does `mem::take` + `clear()` + refill from `self.order` (excluding `HOST_CONNECTION`) + put back, so the `HashMap` allocation/capacity is reused across ticks.
- The gameplay tick now calls `rebuild_firearm_context_scratch` and passes a borrowed lookup over `self.firearm_context_scratch` into `Inventories::update_with_contexts`.

**Invalidation/correctness:** the scratch is fully rebuilt every tick from the current `order`. Removed connections are dropped by `clear()`. Reused `ConnectionId`s receive fresh `firearm_owner_context` values on rebuild. No stale map entries can survive a tick boundary.

### 2. Reusable transmitting-radio scratch (`Inventories`)

- Added `Inventories::update_transmitting: HashSet<ConnectionId>`.
- `update_with_contexts` now reuses it via `mem::take` + `clear()` + `extend(...)` and restores it before returning.

**Invalidation/correctness:** the set is rebuilt from the current `transmitters` iterator every call; old members cannot persist.

### 3. Reusable effect tick buffer

- Added `Effects::take_ticks_into(&mut self, now: f64, due: &mut Vec<(ConnectionId, Effect, u32)>)`.
- Kept `take_ticks()` as a `#[cfg(test)]` convenience wrapper over `take_ticks_into()` to preserve existing tests without dead-code warnings in normal builds.
- Added `Session::effect_ticks_scratch: Vec<(ConnectionId, Status, u32)>`.
- `Session::update_effect_ticks` now uses `mem::take` + `clear()` + `take_ticks_into` + iterate + restore.

**Invalidation/correctness:** buffer is cleared before filling; it only contains ticks returned for the supplied `simulation_now`. The returned/taken buffer is always restored.

### 4. Reusable white-candy expiry scratch (`Effects`)

- Added `Effects::expired_white_scratch: Vec<ConnectionId>`.
- `Effects::advance` now reuses it with `mem::take` + `clear()` + `extend(...)` + restore.

**Invalidation/correctness:** cleared before use; only contains currently expired white-candy connections for this advance call.

## Алгоритмическая сложность до и после

| Path | Before | After | Notes |
|---|---:|---:|---|
| Firearm contexts rebuild | O(P) time, O(P) new HashMap allocation per tick | O(P) time, O(1) amortized allocations after warmup | P = non-host ordered connections. HashMap capacity reused. |
| Inventory transmitting set | O(T) time, O(T_set) allocation per tick | O(T) time, O(1) amortized allocations after warmup | T = transmitters visited; set capacity reused. |
| Effect due ticks | O(E log D) time, O(D) Vec allocation per tick | O(E log D) time, O(1) amortized allocations after warmup | E = tick entries scanned, D = due ticks. Sorting preserved. |
| White-candy expiry scan | O(X) time, O(W) Vec allocation per tick | O(X) time, O(1) amortized allocations after warmup | X = expires entries, W = expired white-candy entries (usually 0). |

No gameplay algorithm or complexity class changed; only allocator churn was reduced.

## Добавленные тесты

In `crates/sl-game/src/session.rs` (unit tests):
- `firearm_context_scratch_rebuild_drops_disconnected_players` — regression against stale cached owner contexts after disconnect/removal from order.
- `firearm_context_scratch_rebuild_refreshes_reused_connection_id` — regression against stale cached owner context when a `ConnectionId` is reused with a different role.

These tests exercise `Session::rebuild_firearm_context_scratch`, which is the real rebuild path used by the gameplay tick.

## Результаты проверок

Executed (through `D:\SLRusted-night\run-locked.ps1` where required):

| Check | Result |
|---|---|
| `cargo check -p sl-game` | PASS |
| `cargo fmt --all` | PASS (no unexpected diffs outside touched files) |
| `cargo clippy -p sl-game --all-targets` | PASS, no warnings |
| `cargo test -p sl-game --lib firearm_context_scratch` | PASS, 2 passed |
| `cargo test -p sl-game --lib -- effects` | PASS, 27 passed |
| `cargo test -p sl-game --lib` | PASS, 461 passed, 0 failed |
| `cargo test -p sl-game --test firearms` | PASS, 8 passed |
| `cargo test -p sl-game --test inventory` | PASS, 1 passed |

Not executed:

| Check | Reason |
|---|---|
| `cargo clippy --workspace --all-targets` | Disk below 100 GiB on `C:` (~59.3 GiB free before this decision). AGENTS requires a clean workspace clippy; I did not create large additional artifacts. This is recorded as a blocker/constraint. |
| Full `cargo test --workspace` | Not required for targeted crate work and unsafe under current disk constraint. |
| Performance benchmarks | Final measurements are intentionally deferred until all parallel night agents finish; concurrent-load measurements would be unreliable. |

## Возможный прирост и степень его достоверности

**Expected effect:** small but real reduction in per-tick allocator churn in the gameplay pipeline, proportional to connected players and active effect/firearm updates. The firearm-context HashMap reuse removes one HashMap allocation per gameplay tick; transmitting/effect scratches remove small Vec/HashSet allocations per tick.

**Confidence:** medium for allocation removal (code-path is direct), low for end-to-end frame-time gain. No isolated before/after benchmark was run in this session because of disk constraints and the cross-agent measurement policy. The change should not be presented as a measured FPS/tick improvement.

## Команды будущих бенчмарков

Run on an isolated machine/session with >=100 GiB free disk and no parallel night-agent load. Compare before/after at the same commit lineage where only this change differs.

```powershell
# Build
& D:\SLRusted-night\run-locked.ps1 cargo build --release -p sl-game --bench '*'  # if benches exist; otherwise use targeted examples/tests

# Targeted lib tests (correctness)
& D:\SLRusted-night\run-locked.ps1 cargo test -p sl-game --lib
& D:\SLRusted-night\run-locked.ps1 cargo test -p sl-game --test firearms
& D:\SLRusted-night\run-locked.ps1 cargo test -p sl-game --test inventory

# Allocation/profiling candidates (future, instrumented build)
# 1. Add temporary counters around firearm context rebuild / take_ticks / update_with_contexts.
# 2. Run existing session/physics benches or sl-bot profiles under identical config.
# 3. Capture allocator stats with dhat/jemalloc/mimalloc tooling in a dedicated profiling branch.
```

Suggested measurement scenarios:
- 10 players / idle round, 600 ticks: compare gameplay tick allocation count and frame upper bounds.
- 20 players / door-heavy and firearm-active scenario: confirm no regressions in `game_tick` and no stale firearm contexts.
- Join/disconnect/reuse connection IDs: verify no stale owner contexts and stable memory.

## Потенциальные риски

- **Scratch lifetime bugs:** `mem::take`/restore pattern must restore scratch on all paths. Current functions have no early returns after taking; future edits must preserve this invariant.
- **Split-borrow assumptions:** the firearm context rebuild relies on Rust field split borrows (`firearm_context_scratch` vs `inventories`/`voice`). This is idiomatic but sensitive to refactors.
- **Behavioral risk is low:** buffers are cleared before reuse; firearm contexts are rebuilt from current order every tick.

## Конфликты с другими направлениями

- **Agent 09 / map-object dirty tracking:** no door/generator/map-object dirty tracking was added.
- **Session/World/main loop rewrites:** not touched; change is local to sl-game scratch reuse.
- **Network replication/physics/SLForge:** no protocol, physics, or SLForge changes.
- **Possible merge conflicts:** `crates/sl-game/src/session.rs` and `session/firearms.rs` are common hot files; other agents touching the same tick block may conflict.

## Что не удалось сделать

- Did not run full workspace clippy due to disk below 100 GiB.
- Did not run full workspace tests.
- Did not produce measured before/after benchmark numbers; deferred by task policy and environment constraints.
- Did not aggressively refactor `Vec<Log>`-returning gameplay APIs; that would be a broad signature churn with higher regression risk.
- Did not change `viewers()`/ready-client formation to scratch buffers because it would require riskier borrow/signature changes.

## Список коммитов

- `8fefdfa` — `Reuse gameplay scratch buffers in hot tick paths`

## Итоговый HEAD

`f408e8a` — `Document gameplay allocation scratch reuse` (before this amend; use `git rev-parse HEAD` for the final amended hash)
