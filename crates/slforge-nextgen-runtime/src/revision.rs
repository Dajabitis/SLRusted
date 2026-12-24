//! Revision value and revision precondition, mirroring the C#
//! `SLForge.NextGen.Runtime.Revisions` primitives used by the damage pipeline.

use std::fmt;

use crate::result::{ErrorCode, OperationError};

/// Monotonic state revision. `INITIAL` (zero) means "not yet mutated".
///
/// Revisions advance only when a mutation is committed; cancelled, rejected,
/// stale and validation-failed actions never advance them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Revision(u64);

impl Revision {
    /// The revision of a state that has never been mutated.
    pub const INITIAL: Revision = Revision(0);

    /// Wraps a raw revision value.
    pub const fn new(value: u64) -> Self {
        Revision(value)
    }

    /// The raw value.
    pub const fn value(self) -> u64 {
        self.0
    }

    /// The next revision. Saturates at `u64::MAX` rather than wrapping.
    pub const fn next(self) -> Self {
        Revision(self.0.saturating_add(1))
    }
}

impl fmt::Display for Revision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Optimistic-concurrency precondition for a revisioned mutation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RevisionPrecondition {
    /// Accept any current revision.
    #[default]
    None,
    /// Accept only an exact current revision.
    Exact(Revision),
}

impl RevisionPrecondition {
    /// The revision the precondition requires, if any.
    pub const fn required(self) -> Option<Revision> {
        match self {
            RevisionPrecondition::None => None,
            RevisionPrecondition::Exact(revision) => Some(revision),
        }
    }

    /// Checks the precondition against the current revision without mutating.
    ///
    /// Returns `None` when satisfied, or a `RevisionMismatch` error when the
    /// precondition is `Exact` and the current revision differs.
    pub fn check(self, current: Revision) -> Option<OperationError> {
        match self {
            RevisionPrecondition::None => None,
            RevisionPrecondition::Exact(expected) if expected == current => None,
            RevisionPrecondition::Exact(expected) => Some(
                OperationError::new(
                    ErrorCode::RevisionMismatch,
                    format!(
                        "expected revision {} but the entity is at revision {}",
                        expected.value(),
                        current.value()
                    ),
                )
                .with_detail("expectedRevision", expected.value().to_string())
                .with_detail("actualRevision", current.value().to_string()),
            ),
        }
    }
}
