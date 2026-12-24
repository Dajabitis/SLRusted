//! Typed operation result, outcome, status, error code and error, mirroring the C#
//! `SLForge.NextGen.Runtime.Results` primitives used by the damage pipeline.
//!
//! Results are values: no operation in this crate fails by throwing for an
//! expected condition (stale entity, revision mismatch, validation failure,
//! cancellation). Only programmer errors (inconsistent use of the API) panic.

use std::fmt;

/// Terminal status of an operation. Mirrors the C#
/// `SLForge.NextGen.Runtime.Results.OperationStatus` members used by the damage slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperationStatus {
    /// The world mutation was applied exactly once.
    Applied,
    /// The world or pipeline rejected the action; no world write.
    Rejected,
    /// A pre-handler vetoed the action; no world write and no post event.
    Cancelled,
    /// The target entity generation was stale; no world write.
    Stale,
    /// The revision precondition did not hold; no world write.
    RevisionMismatch,
    /// The targeted entity does not exist; no world write.
    NotFound,
    /// The action belongs to a round epoch that is no longer current.
    Expired,
    /// A pre-commit invariant failed; no world write.
    ValidationFailed,
    /// A before-damage dispatch hit the per-bus reentrancy depth limit, so no
    /// handler ran and nothing was committed. Parity member for the C# pipeline;
    /// the Rust bus exposes no reentrant path, so this is unreachable in practice.
    CallbackDepthExceeded,
}

impl OperationStatus {
    /// True only for `Applied`.
    pub const fn is_applied(self) -> bool {
        matches!(self, OperationStatus::Applied)
    }
}

/// Stable error codes carried by [`OperationError`]. Mirrors the C#
/// `SLForge.NextGen.Runtime.Results.ErrorCode` members used by the damage slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    /// No error (successful result).
    None,
    /// No live entity occupies the target id.
    EntityNotFound,
    /// The entity slot was reused; the request generation is stale.
    StaleEntity,
    /// The revision precondition failed.
    RevisionMismatch,
    /// A pre-commit invariant failed.
    ValidationFailed,
    /// The action was rejected by a rule or policy (for example a dead victim).
    Rejected,
    /// The action was cancelled by a handler.
    Cancelled,
    /// The action belongs to a round epoch that is no longer current.
    Expired,
    /// The dispatch re-entered the pipeline beyond the depth limit (C# only; no
    /// reentrant access path exists in the Rust mirror).
    CallbackDepthExceeded,
    /// The action was rejected because the caller was not on the owner thread.
    OwnerThreadViolation,
}

/// A structured operation error: stable code, human message and optional details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationError {
    code: ErrorCode,
    message: String,
    details: Vec<(String, String)>,
}

impl OperationError {
    /// Creates an error with the given code and message.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        OperationError {
            code,
            message: message.into(),
            details: Vec::new(),
        }
    }

    /// Adds a key/value detail (builder style).
    pub fn with_detail(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.details.push((key.into(), value.into()));
        self
    }

    /// The stable error code.
    pub const fn code(&self) -> ErrorCode {
        self.code
    }

    /// The human-readable message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The key/value details.
    pub fn details(&self) -> &[(String, String)] {
        &self.details
    }

    /// Looks up a detail value by key.
    pub fn detail(&self, key: &str) -> Option<&str> {
        self.details
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

impl fmt::Display for OperationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.code, self.message)
    }
}

/// Strict result used by the world commit: a success carries a value, a failure
/// carries a typed error and no value. Mirrors C# `OperationResult<T>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationResult<T> {
    status: OperationStatus,
    value: Option<T>,
    error: Option<OperationError>,
}

impl<T> OperationResult<T> {
    /// A successful result carrying the applied value.
    pub fn applied(value: T) -> Self {
        OperationResult {
            status: OperationStatus::Applied,
            value: Some(value),
            error: None,
        }
    }

    /// A non-applied result with no value.
    pub fn failed(status: OperationStatus, error: OperationError) -> Self {
        debug_assert!(
            !status.is_applied(),
            "use OperationResult::applied for success"
        );
        OperationResult {
            status,
            value: None,
            error: Some(error),
        }
    }

    /// The terminal status.
    pub const fn status(&self) -> OperationStatus {
        self.status
    }

    /// True only when the operation was applied.
    pub const fn is_applied(&self) -> bool {
        self.status.is_applied()
    }

    /// True when the result carries no error, exactly like C#
    /// `OperationResult.IsSuccess` (`Error is null`). On the result paths this
    /// crate constructs, `is_success` and `is_applied` agree.
    pub const fn is_success(&self) -> bool {
        self.error.is_none()
    }

    /// Borrows the success payload; always `None` for a failure.
    pub const fn value(&self) -> Option<&T> {
        self.value.as_ref()
    }

    /// Borrows the error; always `None` for a success.
    pub fn error(&self) -> Option<&OperationError> {
        self.error.as_ref()
    }
}

/// Non-throwing outcome that may carry structured data for a non-success status.
/// The damage pipeline returns this so cancelled/rejected actions still expose the
/// decision record. Mirrors C# `OperationOutcome<T>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationOutcome<T> {
    status: OperationStatus,
    value: Option<T>,
    error: Option<OperationError>,
}

impl<T> OperationOutcome<T> {
    /// A success outcome carrying the applied value.
    pub fn success(value: T) -> Self {
        OperationOutcome {
            status: OperationStatus::Applied,
            value: Some(value),
            error: None,
        }
    }

    /// A failed outcome, optionally carrying a decision record as `value`.
    pub fn failure(status: OperationStatus, error: OperationError, value: Option<T>) -> Self {
        debug_assert!(
            !status.is_applied(),
            "use OperationOutcome::success for success"
        );
        OperationOutcome {
            status,
            value,
            error: Some(error),
        }
    }

    /// The terminal status.
    pub const fn status(&self) -> OperationStatus {
        self.status
    }

    /// True when the outcome carries no error, exactly like C#
    /// `OperationOutcome.IsSuccess` (`Error is null`). The pipeline only
    /// constructs success outcomes with status `Applied` and failures with an
    /// error, so for every outcome it produces this is equivalent to
    /// `status == Applied`; the predicate definition itself no longer differs
    /// from C#.
    pub const fn is_success(&self) -> bool {
        self.error.is_none()
    }

    /// Borrows the payload, if any.
    pub const fn value(&self) -> Option<&T> {
        self.value.as_ref()
    }

    /// Takes the payload, if any.
    pub fn into_value(self) -> Option<T> {
        self.value
    }

    /// Borrows the error, if any.
    pub fn error(&self) -> Option<&OperationError> {
        self.error.as_ref()
    }
}
