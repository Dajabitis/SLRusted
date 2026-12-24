//! Rust mirror of the SLForge NextGen runtime event and damage foundation.
//!
//! This crate is the standard-library-only counterpart of the C#
//! `SLForge.NextGen.Runtime` event and damage slice. It implements the same
//! externally observable semantics, not stubs:
//!
//! - deterministic handler order: priority descending, then plugin id
//!   (bytewise), then generation ascending, then subscription sequence;
//! - generation-owned registrations; deactivating or revoking an owner stops
//!   future dispatch;
//! - synchronous `BeforeDamage` dispatch with a detached working copy, a private
//!   staged copy per handler, sticky cancellation, and panic isolation with
//!   per-handler rollback;
//! - validation against generation, liveness, round epoch, revision, amount and
//!   type;
//! - a single compare-and-apply commit against the world, with a revision
//!   precondition and at-most-once application;
//! - an immutable `AfterDamage` post event raised exactly once, only after a
//!   successful commit, with panics isolated and no veto surface;
//! - typed results (`OperationResult` / `OperationOutcome`) carrying stable
//!   statuses and error codes.
//!
//! Structural differences from C#: no owner-thread guard and no reentrant
//! dispatch path exist in this mirror (handlers never receive the bus), so the
//! owner-thread and callback-depth typed failures are not reachable here; the
//! corresponding error codes exist for parity. Command idempotency lives in the
//! command processor, not in this pipeline.
//!
//! Trusted in-process boundary: handlers run in the same process with the same
//! privileges as the runtime. Panic isolation and staged rollback protect state
//! and cooperative plugins from mistakes; they are not a security sandbox.

#![forbid(unsafe_code)]

pub mod event;
pub mod payload;
pub mod pipeline;
pub mod result;
pub mod revision;

pub use event::{
    AfterDispatch, BeforeDispatch, EventBus, EventFault, EventOwner, HandlerInvocation,
    HandlerOutcome, MAX_DISPATCH_DEPTH, SubscribeError, SubscriptionId,
};
pub use payload::{
    AfterDamageArgs, BeforeDamageArgs, DamageCommit, DamageCommitRequest, DamageOutcome,
    DamageRequest, DamageSnapshot, EntityId,
};
pub use pipeline::{
    DamageInvariantFailure, DamagePipeline, DamageValidationResult, DamageValidator, DamageWorld,
};
pub use result::{
    ErrorCode, OperationError, OperationOutcome, OperationResult, OperationStatus,
};
pub use revision::{Revision, RevisionPrecondition};
