//! Resource dependency graph for SLRusted's multicore work.
//!
//! This crate is a pure planning and validation component. It owns no game state, starts no
//! threads and is not wired into the production server path. One authoritative world remains
//! owned by the resource architecture; this crate only records which resources each system
//! declares, computes a safe DAG and precomputes deterministic stages.
//!
//! # Invariants
//!
//! - `Read` + `Read` is compatible; any access involving two writers, or a writer against a
//!   reader, forces an ordering edge.
//! - Explicit `depends_on` edges always win over the stable-id tie-break used for conflicts.
//! - Owner-thread systems never share a stage with worker systems; worker scopes reject them.
//! - A stage's `commit_order` is sorted by stable [`SystemId`] and is the only legal order for
//!   applying prepared results, regardless of task completion order.
//! - The graph is built once from immutable declarations and reused through [`GraphCache`].
//! - Boundary scopes in [`boundary`] catch accesses that were not declared; they do not replace
//!   typed borrows or safe prepared data in the resource architecture.
//!
//! # Integration contract for other agents
//!
//! Resource Architecture supplies stable ids and typed handles; map them to [`ResourceId`]
//! and declare them in [`ResourceDecl`]. Scheduler consumes [`ExecutionPlan`] stage by stage.
//! Worker Pool executes only [`Stage::systems`] from worker stages and returns prepared
//! results tagged with their [`SystemId`]. The owner thread applies those results in
//! [`Stage::commit_order`]. Plugins and CLR callbacks use [`OwnerScope`], never
//! [`AccessScope`].

pub mod boundary;
pub mod decl;
pub mod diagnostics;
pub mod graph;
pub mod ids;

pub use boundary::{AccessScope, AccessViolation, OwnerScope, UsageReport};
pub use decl::{AccessMode, ExecutionContext, ResourceAccess, ResourceDecl, SystemDecl};
pub use diagnostics::{BlockReason, PairDiagnostic};
pub use graph::{DependencyGraph, ExecutionPlan, GraphBuilder, GraphCache, GraphError, Stage};
pub use ids::{ResourceId, SystemId};
