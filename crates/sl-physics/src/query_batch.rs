//! Batched, order-preserving execution of read-only physics queries.
//!
//! This module does not own a thread pool and does not change how the Rapier simulation advances.
//! The authoritative [`PhysicsWorld`] stays the only owner of the geometry: a [`QueryView`] borrows
//! it immutably for the whole batch, so Rust forbids moving doors, chambers, hitboxes or any other
//! collider while tasks are in flight. Each task gets the same shared view and writes no game
//! state; the caller applies the ordered results after the batch returns.
//!
//! An external executor supplies the parallelism through [`QueryExecutor::map`]. [`SequentialExecutor`]
//! is the fallback used below the configured threshold and by equivalence tests.

use thiserror::Error;

use crate::math::{Vec3, add, length, scale, sub};
use crate::{Filter, Hit, Overlap, PhysicsWorld};

/// Keep small batches on the owner thread: spawning/scoping work costs more than a few BVH walks.
/// This is a scheduling constant, not a game value.
pub const DEFAULT_PARALLEL_THRESHOLD: usize = 16;
/// A hard bound on one batch. Inputs are borrowed slices, but an unbounded batch would still let a
/// caller retain an immutable world view for an arbitrarily long time.
pub const MAX_BATCH_QUERIES: usize = 8_192;
/// Sample spacing for the sampled capsule helpers, in metres.
const CAPSULE_SAMPLE_SPACING: f32 = 0.25;
/// Upper bound on capsule samples so a malformed query cannot turn into thousands of sweeps.
pub const MAX_CAPSULE_SAMPLES: u8 = 16;
/// Endpoints plus the middle by default: existing movement code sweeps the end spheres, and the
/// middle sample closes the gap for short capsules.
pub const DEFAULT_CAPSULE_SAMPLES: u8 = 3;

#[allow(dead_code)]
fn assert_world_is_send_sync() {
    fn assert<T: Send + Sync>() {}
    assert::<PhysicsWorld>();
}

/// A read-only geometry snapshot. The borrow, not a copied scene, is what keeps the snapshot valid:
/// no `&mut PhysicsWorld` can exist until every view and every result derived from it is dropped.
#[derive(Clone, Copy, Debug)]
pub struct QueryView<'a> {
    world: &'a PhysicsWorld,
    epoch: u64,
}

impl<'a> QueryView<'a> {
    /// Freezes the current geometry for a batch. Create this after doors, chambers and hitbox poses
    /// have been updated for the frame.
    pub fn new(world: &'a PhysicsWorld) -> Self {
        Self {
            world,
            epoch: world.revision(),
        }
    }

    /// The shared, immutable world every task reads.
    pub fn world(&self) -> &'a PhysicsWorld {
        self.world
    }

    /// Geometry revision captured when the view was made. Useful to log or assert that the same
    /// frame was used when results are applied.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
}

/// Declarative resources a query touches. All current queries are read-only; `writes` is always
/// empty so a dependency graph can schedule them next to other readers of the same world.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct QueryResources {
    pub static_bvh: bool,
    pub moving_bodies: bool,
    pub animated_panels: bool,
    pub hitbox_world: bool,
}

impl QueryResources {
    fn all() -> Self {
        Self {
            static_bvh: true,
            moving_bodies: true,
            animated_panels: true,
            hitbox_world: true,
        }
    }
}

/// The declared footprint of a query: reads every part of the supplied world, writes nothing.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct QueryFootprint {
    pub reads: QueryResources,
    pub writes: QueryResources,
}

/// One independent physics query. All parameters are plain immutable data, so a batch can be
/// prepared before any worker starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Query {
    /// `Physics.Raycast`.
    Ray {
        origin: Vec3,
        dir: Vec3,
        max: f32,
        filter: Filter,
    },
    /// `Physics.RaycastAll`.
    RayAll {
        origin: Vec3,
        dir: Vec3,
        max: f32,
        filter: Filter,
    },
    /// `Physics.Linecast` (line of sight).
    Line {
        from: Vec3,
        to: Vec3,
        filter: Filter,
    },
    /// `Physics.SphereCast`.
    SphereCast {
        origin: Vec3,
        radius: f32,
        dir: Vec3,
        max: f32,
        filter: Filter,
    },
    /// `Physics.SphereCastAll`, including initial overlaps at distance zero.
    SphereCastAll {
        origin: Vec3,
        radius: f32,
        dir: Vec3,
        max: f32,
        filter: Filter,
    },
    /// Swept capsule, sampled as sphere casts along the segment. Not an exact PhysX capsule sweep;
    /// it matches the existing movement code's end-sphere approximation and extends it inward.
    CapsuleCast {
        from: Vec3,
        to: Vec3,
        radius: f32,
        dir: Vec3,
        max: f32,
        filter: Filter,
        samples: u8,
    },
    /// Union of sphere overlaps along a capsule segment, deduplicated by instance index.
    CapsuleOverlap {
        from: Vec3,
        to: Vec3,
        radius: f32,
        filter: Filter,
        samples: u8,
    },
    /// `Physics.CheckSphere`.
    SphereCheck {
        center: Vec3,
        radius: f32,
        filter: Filter,
    },
    /// `Physics.OverlapSphere`.
    SphereOverlap {
        center: Vec3,
        radius: f32,
        filter: Filter,
    },
}

impl Query {
    /// What this query reads and writes, for explicit dependency declaration.
    pub fn footprint(&self) -> QueryFootprint {
        QueryFootprint {
            reads: QueryResources::all(),
            writes: QueryResources::default(),
        }
    }

    /// Rejects non-finite parameters, negative distances/radii and invalid sample counts before any
    /// worker is started. A zero direction is allowed: the underlying query returns no hit.
    pub fn is_valid(&self) -> bool {
        let vec = |v: Vec3| v.iter().all(|c| c.is_finite());
        let scalars = |values: &[f32]| values.iter().all(|v| v.is_finite());
        match *self {
            Self::Ray {
                origin, dir, max, ..
            }
            | Self::RayAll {
                origin, dir, max, ..
            } => vec(origin) && vec(dir) && max.is_finite() && max >= 0.0,
            Self::Line { from, to, .. } => vec(from) && vec(to),
            Self::SphereCast {
                origin,
                radius,
                dir,
                max,
                ..
            }
            | Self::SphereCastAll {
                origin,
                radius,
                dir,
                max,
                ..
            } => vec(origin) && vec(dir) && scalars(&[radius, max]) && radius >= 0.0 && max >= 0.0,
            Self::CapsuleCast {
                from,
                to,
                radius,
                dir,
                max,
                samples,
                ..
            } => {
                vec(from)
                    && vec(to)
                    && vec(dir)
                    && scalars(&[radius, max])
                    && radius >= 0.0
                    && max >= 0.0
                    && (2..=MAX_CAPSULE_SAMPLES).contains(&samples)
            }
            Self::CapsuleOverlap {
                from,
                to,
                radius,
                samples,
                ..
            } => {
                vec(from)
                    && vec(to)
                    && radius.is_finite()
                    && radius >= 0.0
                    && (2..=MAX_CAPSULE_SAMPLES).contains(&samples)
            }
            Self::SphereCheck { center, radius, .. }
            | Self::SphereOverlap { center, radius, .. } => {
                vec(center) && radius.is_finite() && radius >= 0.0
            }
        }
    }
}

/// Result of one query, in the same slot as its input.
#[derive(Clone, Debug, PartialEq)]
pub enum QueryResult {
    Hit(Option<Hit>),
    Hits(Vec<Hit>),
    Flag(bool),
    Overlaps(Vec<Overlap>),
}

/// A query tagged with the player/object that prepared it. The tag never influences evaluation; it
/// only lets the caller apply results to the right owner in a deterministic pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IndexedQuery {
    pub owner: u32,
    pub query: Query,
}

/// The result paired with the original owner tag.
#[derive(Clone, Debug, PartialEq)]
pub struct IndexedResult {
    pub owner: u32,
    pub result: QueryResult,
}

/// Why a batch was refused.
#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)]
pub enum QueryBatchError {
    #[error("query batch of {len} exceeds the cap {cap}")]
    TooManyQueries { len: usize, cap: usize },
    #[error("query at index {index} has invalid parameters")]
    InvalidQuery { index: usize },
}

/// Sequential/parallel choice, independent of the executor implementation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BatchConfig {
    pub parallel_at: usize,
    pub max_queries: usize,
}

impl Default for BatchConfig {
    fn default() -> Self {
        Self {
            parallel_at: DEFAULT_PARALLEL_THRESHOLD,
            max_queries: MAX_BATCH_QUERIES,
        }
    }
}

impl BatchConfig {
    /// Whether a batch of `len` queries should go to a parallel executor.
    pub fn use_parallel(&self, len: usize, executor_is_parallel: bool) -> bool {
        executor_is_parallel && len >= self.parallel_at.max(1) && len <= self.max_queries
    }
}

/// Supplied by the integration layer's worker pool. `map` must return results in input order;
/// no query-specific pool is created here.
pub trait QueryExecutor {
    /// False for the sequential fallback. Parallel implementations must override this.
    fn is_parallel(&self) -> bool {
        false
    }

    /// Calls `work(i)` for `0..count` and returns one result per index, in index order.
    fn map<T, F>(&self, count: usize, work: F) -> Vec<T>
    where
        T: Send,
        F: Fn(usize) -> T + Sync + Send;
}

/// The owner-thread fallback. No threads, no queues.
#[derive(Clone, Copy, Debug, Default)]
pub struct SequentialExecutor;

impl QueryExecutor for SequentialExecutor {
    fn map<T, F>(&self, count: usize, work: F) -> Vec<T>
    where
        T: Send,
        F: Fn(usize) -> T + Sync + Send,
    {
        let mut out = Vec::with_capacity(count);
        for index in 0..count {
            out.push(work(index));
        }
        out
    }
}

/// Runs a prepared batch against one immutable world view.
pub struct QueryBatch<'a, E: QueryExecutor + ?Sized> {
    view: QueryView<'a>,
    executor: &'a E,
    config: BatchConfig,
}

impl<'a, E: QueryExecutor + ?Sized> QueryBatch<'a, E> {
    pub fn new(view: QueryView<'a>, executor: &'a E) -> Self {
        Self {
            view,
            executor,
            config: BatchConfig::default(),
        }
    }

    pub fn with_config(view: QueryView<'a>, executor: &'a E, config: BatchConfig) -> Self {
        Self {
            view,
            executor,
            config,
        }
    }

    /// Executes the batch, using the executor only when the threshold allows it. Results keep the
    /// input order even when tasks finish out of order.
    pub fn run(&self, queries: &[Query]) -> Result<Vec<QueryResult>, QueryBatchError> {
        self.validate(queries)?;
        if self
            .config
            .use_parallel(queries.len(), self.executor.is_parallel())
        {
            let view = self.view;
            return Ok(self.executor.map(queries.len(), |index| {
                evaluate(view.world(), queries[index])
            }));
        }
        Ok(self.sequential(queries))
    }

    /// The same batch on the calling thread, for equivalence checks and small frames.
    pub fn run_sequential(&self, queries: &[Query]) -> Result<Vec<QueryResult>, QueryBatchError> {
        self.validate(queries)?;
        Ok(self.sequential(queries))
    }

    /// Runs tagged queries and keeps their owner tags with the ordered results.
    pub fn run_indexed(
        &self,
        queries: &[IndexedQuery],
    ) -> Result<Vec<IndexedResult>, QueryBatchError> {
        let plain: Vec<Query> = queries.iter().map(|q| q.query).collect();
        let results = self.run(&plain)?;
        Ok(Self::attach_owners(queries, results))
    }

    /// Tagged queries on the calling thread, for equivalence checks.
    pub fn run_indexed_sequential(
        &self,
        queries: &[IndexedQuery],
    ) -> Result<Vec<IndexedResult>, QueryBatchError> {
        let plain: Vec<Query> = queries.iter().map(|q| q.query).collect();
        let results = self.run_sequential(&plain)?;
        Ok(Self::attach_owners(queries, results))
    }

    fn attach_owners(queries: &[IndexedQuery], results: Vec<QueryResult>) -> Vec<IndexedResult> {
        queries
            .iter()
            .zip(results)
            .map(|(query, result)| IndexedResult {
                owner: query.owner,
                result,
            })
            .collect()
    }

    fn validate(&self, queries: &[Query]) -> Result<(), QueryBatchError> {
        if queries.len() > self.config.max_queries {
            return Err(QueryBatchError::TooManyQueries {
                len: queries.len(),
                cap: self.config.max_queries,
            });
        }
        for (index, query) in queries.iter().enumerate() {
            if !query.is_valid() {
                return Err(QueryBatchError::InvalidQuery { index });
            }
        }
        Ok(())
    }

    fn sequential(&self, queries: &[Query]) -> Vec<QueryResult> {
        queries
            .iter()
            .map(|query| evaluate(self.view.world(), *query))
            .collect()
    }
}

fn lerp(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    add(a, scale(sub(b, a), t))
}

fn capsule_samples(from: Vec3, to: Vec3, radius: f32, requested: u8) -> Vec<Vec3> {
    let span = length(sub(to, from));
    let needed = (span / CAPSULE_SAMPLE_SPACING.max(radius)).ceil() as usize;
    let steps = needed.max(1).min(usize::from(requested) - 1);
    (0..=steps)
        .map(|i| lerp(from, to, i as f32 / steps as f32))
        .collect()
}

fn evaluate(world: &PhysicsWorld, query: Query) -> QueryResult {
    match query {
        Query::Ray {
            origin,
            dir,
            max,
            filter,
        } => QueryResult::Hit(world.raycast(origin, dir, max, filter)),
        Query::RayAll {
            origin,
            dir,
            max,
            filter,
        } => QueryResult::Hits(world.raycast_all(origin, dir, max, filter)),
        Query::Line { from, to, filter } => QueryResult::Flag(world.linecast(from, to, filter)),
        Query::SphereCast {
            origin,
            radius,
            dir,
            max,
            filter,
        } => QueryResult::Hit(world.sphere_cast(origin, radius, dir, max, filter)),
        Query::SphereCastAll {
            origin,
            radius,
            dir,
            max,
            filter,
        } => QueryResult::Hits(world.sphere_cast_all(origin, radius, dir, max, filter)),
        Query::CapsuleCast {
            from,
            to,
            radius,
            dir,
            max,
            filter,
            samples,
        } => {
            let mut best: Option<Hit> = None;
            for center in capsule_samples(from, to, radius, samples) {
                if let Some(hit) = world.sphere_cast(center, radius, dir, max, filter)
                    && best.is_none_or(|b| hit.distance < b.distance)
                {
                    best = Some(hit);
                }
            }
            QueryResult::Hit(best)
        }
        Query::CapsuleOverlap {
            from,
            to,
            radius,
            filter,
            samples,
        } => {
            let mut out = Vec::new();
            for center in capsule_samples(from, to, radius, samples) {
                out.extend(world.overlap_sphere(center, radius, filter));
            }
            out.sort_by_key(|o| o.instance);
            out.dedup_by_key(|o| o.instance);
            QueryResult::Overlaps(out)
        }
        Query::SphereCheck {
            center,
            radius,
            filter,
        } => QueryResult::Flag(world.check_sphere(center, radius, filter)),
        Query::SphereOverlap {
            center,
            radius,
            filter,
        } => QueryResult::Overlaps(world.overlap_sphere(center, radius, filter)),
    }
}

/// A player/object described by immutable physics data. The preparation helpers below need no
/// game state, so they can be called on the owner thread before a batch starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerQuery {
    pub owner: u32,
    /// Capsule centre.
    pub center: Vec3,
    pub camera: Vec3,
    pub forward: Vec3,
    pub radius: f32,
    pub height: f32,
    /// Reach of the movement sweep and the hit-detection ray.
    pub reach: f32,
}

/// An independent line-of-sight pair.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LosQuery {
    pub owner: u32,
    pub from: Vec3,
    pub to: Vec3,
}

/// Ground/movement sweeps for each player, in input order.
pub fn prepare_movement_queries(players: &[PlayerQuery], filter: Filter) -> Vec<IndexedQuery> {
    players
        .iter()
        .flat_map(|p| {
            let half = (p.height * 0.5).max(p.radius);
            let from = [p.center[0], p.center[1] - half + p.radius, p.center[2]];
            let to = [p.center[0], p.center[1] + half - p.radius, p.center[2]];
            [
                IndexedQuery {
                    owner: p.owner,
                    query: Query::SphereCast {
                        origin: p.center,
                        radius: p.radius,
                        dir: [0.0, -1.0, 0.0],
                        max: p.height,
                        filter,
                    },
                },
                IndexedQuery {
                    owner: p.owner,
                    query: Query::CapsuleCast {
                        from,
                        to,
                        radius: p.radius,
                        dir: p.forward,
                        max: p.reach,
                        filter,
                        samples: DEFAULT_CAPSULE_SAMPLES,
                    },
                },
            ]
        })
        .collect()
}

/// Area overlaps around each player.
pub fn prepare_overlap_queries(players: &[PlayerQuery], filter: Filter) -> Vec<IndexedQuery> {
    players
        .iter()
        .map(|p| IndexedQuery {
            owner: p.owner,
            query: Query::SphereOverlap {
                center: p.center,
                radius: p.radius,
                filter,
            },
        })
        .collect()
}

/// Hitscan/hit-detection rays for each player. For role hitboxes the caller first transforms the
/// ray into that model's space; the query itself stays independent of other players.
pub fn prepare_hit_detection_queries(players: &[PlayerQuery], filter: Filter) -> Vec<IndexedQuery> {
    players
        .iter()
        .map(|p| IndexedQuery {
            owner: p.owner,
            query: Query::Ray {
                origin: p.camera,
                dir: p.forward,
                max: p.reach,
                filter,
            },
        })
        .collect()
}

/// Line-of-sight checks, each with its own owner tag.
pub fn prepare_line_of_sight_queries(pairs: &[LosQuery], filter: Filter) -> Vec<IndexedQuery> {
    pairs
        .iter()
        .map(|pair| IndexedQuery {
            owner: pair.owner,
            query: Query::Line {
                from: pair.from,
                to: pair.to,
                filter,
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::math::Affine;
    use crate::{PanelMotion, Shape};

    /// A test-only adapter: it borrows the caller's scope, chunks indices and writes each result
    /// into its own slot. It is deliberately not a persistent pool and is not exported.
    #[derive(Clone, Copy)]
    struct ScopedExecutor {
        threads: usize,
    }

    impl QueryExecutor for ScopedExecutor {
        fn is_parallel(&self) -> bool {
            self.threads > 1
        }

        fn map<T, F>(&self, count: usize, work: F) -> Vec<T>
        where
            T: Send,
            F: Fn(usize) -> T + Sync + Send,
        {
            let slots: Vec<Mutex<Option<T>>> = (0..count).map(|_| Mutex::new(None)).collect();
            let threads = self.threads.max(1).min(count.max(1));
            let chunk = count.div_ceil(threads);
            std::thread::scope(|scope| {
                for start in (0..count).step_by(chunk) {
                    let end = (start + chunk).min(count);
                    let slots = &slots;
                    let work = &work;
                    scope.spawn(move || {
                        for (offset, slot) in slots[start..end].iter().enumerate() {
                            let value = work(start + offset);
                            *slot.lock().expect("result slot poisoned") = Some(value);
                        }
                    });
                }
            });
            slots
                .into_iter()
                .map(|slot| {
                    slot.into_inner()
                        .expect("result slot poisoned")
                        .expect("result slot not filled")
                })
                .collect()
        }
    }

    fn box_placement(center: Vec3, size: Vec3, layer: u8) -> crate::Placement {
        (
            Shape::Box,
            Affine::from_pose(center, [0.0, 0.0, 0.0, 1.0]).then(&Affine::scaling(size)),
            layer,
            false,
            0,
            0,
        )
    }

    fn layer_world() -> crate::Layers {
        crate::Layers {
            names: vec!["Default".into(), "Hitbox".into()],
            collision_matrix: vec![1, 2],
        }
    }

    fn with_group(mut placement: crate::ColliderPlacement, group: u32) -> crate::ColliderPlacement {
        let (shape, transform, layer, trigger, _, owner) = placement.geometry;
        placement.geometry = (shape, transform, layer, trigger, group, owner);
        placement
    }

    fn fixture(objects: usize) -> PhysicsWorld {
        let mut placed = Vec::new();
        placed.push(box_placement([0.0, -0.5, 0.0], [80.0, 1.0, 80.0], 0));
        for index in 0..objects {
            let x = -30.0 + (index % 12) as f32 * 5.0;
            let z = -30.0 + (index / 12) as f32 * 5.0;
            placed.push(box_placement([x, 1.0, z], [1.2, 2.0, 1.2], 0));
        }
        // A hitbox-like collider in a query-only layer; it never enters Rapier.
        placed.push((
            Shape::Sphere {
                center: [3.0, 1.4, 3.0],
                radius: 0.4,
            },
            Affine::IDENTITY,
            1,
            false,
            0,
            7,
        ));
        PhysicsWorld::new(layer_world(), Vec::new(), placed)
    }

    fn workload(players: usize) -> Vec<PlayerQuery> {
        (0..players)
            .map(|index| {
                let lane = (index % 10) as f32 * 2.0 - 9.0;
                let row = (index / 10) as f32 * 3.0 - 6.0;
                PlayerQuery {
                    owner: index as u32 + 1,
                    center: [lane, 1.0, row],
                    camera: [lane, 1.6, row],
                    forward: [0.0, 0.0, 1.0],
                    radius: 0.35,
                    height: 1.8,
                    reach: 12.0,
                }
            })
            .collect()
    }

    fn all_queries(players: &[PlayerQuery]) -> Vec<IndexedQuery> {
        let solid = Filter::solid(1);
        let mut out = prepare_movement_queries(players, solid);
        out.extend(prepare_overlap_queries(players, solid));
        out.extend(prepare_hit_detection_queries(players, solid));
        let pairs: Vec<LosQuery> = players
            .iter()
            .map(|p| LosQuery {
                owner: p.owner,
                from: p.camera,
                to: add(p.camera, scale(p.forward, p.reach)),
            })
            .collect();
        out.extend(prepare_line_of_sight_queries(&pairs, solid));
        out
    }

    fn assert_batches_match(world: &PhysicsWorld, queries: &[IndexedQuery]) {
        let executor = ScopedExecutor { threads: 3 };
        let view = QueryView::new(world);
        let batch = QueryBatch::new(view, &executor);
        let parallel = batch.run_indexed(queries).expect("valid workload");
        let sequential = batch
            .run_indexed_sequential(queries)
            .expect("valid workload");
        assert_eq!(parallel, sequential);
        assert_eq!(queries.len(), parallel.len());
        for (input, output) in queries.iter().zip(&parallel) {
            assert_eq!(input.owner, output.owner);
        }
        assert_eq!(batch.view.epoch(), world.revision());
    }

    #[test]
    fn threshold_keeps_small_batches_on_the_owner_thread() {
        let config = BatchConfig::default();
        assert!(!config.use_parallel(DEFAULT_PARALLEL_THRESHOLD - 1, true));
        assert!(config.use_parallel(DEFAULT_PARALLEL_THRESHOLD, true));
        assert!(!config.use_parallel(DEFAULT_PARALLEL_THRESHOLD, false));
        assert!(!config.use_parallel(MAX_BATCH_QUERIES + 1, true));
        assert_eq!(config.max_queries, MAX_BATCH_QUERIES);
    }

    #[test]
    fn invalid_queries_are_rejected_before_execution() {
        let world = fixture(4);
        let executor = SequentialExecutor;
        let batch = QueryBatch::new(QueryView::new(&world), &executor);
        let bad = Query::Ray {
            origin: [f32::NAN, 0.0, 0.0],
            dir: [1.0, 0.0, 0.0],
            max: 1.0,
            filter: Filter::solid(1),
        };
        assert_eq!(
            batch.run(&[bad]),
            Err(QueryBatchError::InvalidQuery { index: 0 })
        );
        assert_eq!(
            batch.run(&vec![
                Query::Line {
                    from: [0.0; 3],
                    to: [1.0; 3],
                    filter: Filter::solid(1),
                };
                MAX_BATCH_QUERIES + 1
            ]),
            Err(QueryBatchError::TooManyQueries {
                len: MAX_BATCH_QUERIES + 1,
                cap: MAX_BATCH_QUERIES,
            })
        );
    }

    #[test]
    fn batches_match_sequential_for_20_64_and_100_players() {
        for count in [20, 64, 100] {
            let world = fixture(240);
            let players = workload(count);
            assert_batches_match(&world, &all_queries(&players));
        }
    }

    #[test]
    fn corners_overlaps_and_hitboxes_keep_their_order() {
        let world = fixture(240);
        let players = workload(20);
        let filter = Filter::solid(1);
        let mut queries = all_queries(&players);
        for player in &players {
            queries.push(IndexedQuery {
                owner: player.owner,
                query: Query::SphereCastAll {
                    origin: player.center,
                    radius: player.radius,
                    dir: player.forward,
                    max: player.reach,
                    filter,
                },
            });
            queries.push(IndexedQuery {
                owner: player.owner,
                query: Query::RayAll {
                    origin: player.camera,
                    dir: player.forward,
                    max: player.reach,
                    filter,
                },
            });
            queries.push(IndexedQuery {
                owner: player.owner,
                query: Query::CapsuleOverlap {
                    from: player.center,
                    to: add(player.center, [0.0, 1.0, 0.0]),
                    radius: player.radius,
                    filter,
                    samples: DEFAULT_CAPSULE_SAMPLES,
                },
            });
        }
        assert_batches_match(&world, &queries);

        // Query-only hitbox layer: a ray and an overlap both find the same collider.
        let hitbox = Filter::from(2);
        let hitbox_queries = [
            Query::Ray {
                origin: [3.0, 1.4, 0.0],
                dir: [0.0, 0.0, 1.0],
                max: 10.0,
                filter: hitbox,
            },
            Query::SphereOverlap {
                center: [3.0, 1.4, 3.0],
                radius: 0.5,
                filter: hitbox,
            },
        ];
        let executor = ScopedExecutor { threads: 2 };
        let batch = QueryBatch::new(QueryView::new(&world), &executor);
        let results = batch.run(&hitbox_queries).expect("valid hitbox queries");
        assert!(matches!(results[0], QueryResult::Hit(Some(_))));
        match &results[1] {
            QueryResult::Overlaps(list) => {
                assert_eq!(list.len(), 1);
                assert_eq!(list[0].layer, 1);
                assert_eq!(list[0].owner, 7);
            }
            other => panic!("expected overlaps, got {other:?}"),
        }
    }

    #[test]
    fn revisions_track_moving_platforms_and_animated_doors() {
        let mut chamber =
            crate::ColliderPlacement::from(box_placement([0.0, 0.0, 0.0], [1.0, 2.0, 1.0], 0));
        chamber.path = "Chamber/Leaf".into();
        let mut door = with_group(
            crate::ColliderPlacement::from(box_placement([1.0, 1.0, -6.0], [1.0, 2.0, 0.2], 0)),
            42,
        );
        door.panel_motions = vec![PanelMotion {
            delta: [0.0, 0.0, 3.0],
            base: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            pivot: [0.0; 3],
        }];
        door.panel_center = [0.0; 3];
        let mut world = PhysicsWorld::from_placements(layer_world(), Vec::new(), [chamber, door]);
        world.add_body(
            9000,
            vec![box_placement([0.0, 0.0, 0.0], [1.0, 2.0, 1.0], 0)],
        );
        world.set_body_pose(9000, [10.0, 1.0, 10.0], [0.0, 0.0, 0.0, 1.0]);
        world.register_body_panels(9000);
        world.register_group_panels(42);

        let ray = Query::Ray {
            origin: [0.0, 1.0, 0.0],
            dir: [1.0, 0.0, 0.0],
            max: 20.0,
            filter: Filter::solid(1),
        };
        let door_ray = Query::Ray {
            origin: [1.0, 1.0, -10.0],
            dir: [0.0, 0.0, 1.0],
            max: 8.0,
            filter: Filter::solid(1),
        };
        let executor = ScopedExecutor { threads: 2 };
        let (epoch, before) = {
            let view = QueryView::new(&world);
            let batch = QueryBatch::new(view, &executor);
            (
                batch.view.epoch(),
                batch.run(&[ray, door_ray]).expect("valid queries"),
            )
        };
        assert!(matches!(before[0], QueryResult::Hit(None)));
        assert!(matches!(before[1], QueryResult::Hit(Some(_))));

        assert!(world.set_body_pose(9000, [2.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]));
        world.set_group_progress(42, 1.0);
        world.set_group_trigger(42, true);
        world.set_group_enabled(42, false);
        let (moved_epoch, after) = {
            let view = QueryView::new(&world);
            let batch = QueryBatch::new(view, &executor);
            (
                batch.view.epoch(),
                batch.run(&[ray, door_ray]).expect("valid queries"),
            )
        };
        assert!(moved_epoch > epoch);
        assert!(matches!(after[0], QueryResult::Hit(Some(_))));
        // A disabled group is invisible.
        assert!(matches!(after[1], QueryResult::Hit(None)));

        world.set_group_enabled(42, true);
        // Closing keeps the leaf as a trigger: solid queries skip it, trigger queries see it.
        let (_, trigger_view) = {
            let view = QueryView::new(&world);
            let batch = QueryBatch::new(view, &executor);
            (
                batch.view.epoch(),
                batch
                    .run(&[Query::Ray {
                        origin: [1.0, 1.0, -10.0],
                        dir: [0.0, 0.0, 1.0],
                        max: 8.0,
                        filter: Filter::from(1),
                    }])
                    .expect("valid queries"),
            )
        };
        assert!(matches!(trigger_view[0], QueryResult::Hit(Some(_))));
        world.set_group_trigger(42, false);
        let solid_view = {
            let view = QueryView::new(&world);
            let batch = QueryBatch::new(view, &executor);
            batch.run(&[ray, door_ray]).expect("valid queries")
        };
        assert!(matches!(solid_view[1], QueryResult::Hit(Some(_))));
        assert!(world.remove_body(9000));
        assert!(QueryView::new(&world).epoch() > moved_epoch);
    }

    #[test]
    fn rotating_panel_sweep_stays_consistent_between_sequential_and_batched_reads() {
        let mut panel = with_group(
            crate::ColliderPlacement::from(box_placement([1.0, 1.0, 0.0], [1.0, 2.0, 1.0], 0)),
            7,
        );
        panel.panel_motions = vec![PanelMotion {
            delta: [0.0; 3],
            base: [0.0; 3],
            rotation: [
                0.0,
                0.0,
                std::f32::consts::FRAC_1_SQRT_2,
                std::f32::consts::FRAC_1_SQRT_2,
            ],
            pivot: [0.0; 3],
        }];
        let mut world = PhysicsWorld::from_placements(layer_world(), Vec::new(), [panel]);
        world.register_group_panels(7);
        let ray_at = |x: f32| Query::Ray {
            origin: [x, 1.0, -5.0],
            dir: [0.0, 0.0, 1.0],
            max: 12.0,
            filter: Filter::solid(1),
        };
        // Twenty rays cross the threshold, so the comparison really exercises the external
        // executor rather than only the sequential fallback.
        let rays: Vec<IndexedQuery> = (0..20)
            .map(|i| IndexedQuery {
                owner: i as u32,
                query: ray_at(0.5 + i as f32 * 0.05),
            })
            .collect();
        for progress in [0.0, 0.25, 0.5, 0.75, 1.0] {
            world.set_group_progress(7, progress);
            assert_batches_match(&world, &rays);
        }
        world.set_group_progress(7, 0.0);
        let closed = QueryView::new(&world).world().raycast(
            [1.0, 1.0, -5.0],
            [0.0, 0.0, 1.0],
            12.0,
            Filter::solid(1),
        );
        world.set_group_progress(7, 1.0);
        let open = QueryView::new(&world).world().raycast(
            [1.0, 1.0, -5.0],
            [0.0, 0.0, 1.0],
            12.0,
            Filter::solid(1),
        );
        assert!(closed.is_some() && open.is_none());
    }
}
