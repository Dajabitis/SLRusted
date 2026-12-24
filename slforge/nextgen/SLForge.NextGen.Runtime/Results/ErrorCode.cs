namespace SLForge.NextGen.Runtime.Results;

/// <summary>
/// Stable, typed error codes carried by <see cref="OperationError"/>. Values are part of the public
/// contract; never renumber or remove an existing member. Add new members at the end.
/// </summary>
public enum ErrorCode
{
    /// <summary>No error. Only valid on a success result.</summary>
    None = 0,

    /// <summary>The target entity could not be found.</summary>
    EntityNotFound = 1,

    /// <summary>The target entity is stale, invalidated, or not owned by the current generation.</summary>
    StaleEntity = 2,

    /// <summary>The supplied expected revision did not match the entity's current revision.</summary>
    RevisionMismatch = 3,

    /// <summary>Input or payload validation failed.</summary>
    ValidationFailed = 4,

    /// <summary>The command envelope itself is malformed (missing/blank id, negative epoch, etc.).</summary>
    InvalidCommand = 5,

    /// <summary>The command requires an expected revision and none was supplied.</summary>
    MissingRevision = 6,

    /// <summary>The operation was cancelled by a handler or policy.</summary>
    Cancelled = 7,

    /// <summary>The operation was rejected by a rule or policy.</summary>
    Rejected = 8,

    /// <summary>The round or generation that admitted the command is no longer current.</summary>
    Expired = 9,

    /// <summary>The command or operation is not supported.</summary>
    Unsupported = 10,

    /// <summary>The command id was already processed; the original result was returned.</summary>
    AlreadyProcessed = 11,

    /// <summary>The entity id does not match the target recorded in the command envelope.</summary>
    EntityMismatch = 12,

    /// <summary>The command was admitted in a different generation than the one being committed.</summary>
    GenerationMismatch = 13,

    /// <summary>The command was admitted in a different round epoch than the one being committed.</summary>
    RoundMismatch = 14,

    /// <summary>
    /// The command handler threw an exception. The exception is isolated and surfaced as a typed failure,
    /// but the handler may already have applied side effects, so the outcome is unknown; the command is not
    /// retried under the same id.
    /// </summary>
    HandlerFault = 15,

    /// <summary>The deduplication cache or entity has been disposed/closed.</summary>
    Disposed = 16,

    /// <summary>The command could not be applied because the revision space was exhausted.</summary>
    RevisionOverflow = 17,

    /// <summary>
    /// A callback/dispatch re-entered the event pipeline beyond the configured depth limit (AC-PRE-05)
    /// and was rejected. The operation was not applied, and no post-dispatch notification is emitted.
    /// </summary>
    CallbackDepthExceeded = 18,

    /// <summary>
    /// An operation that must run on the generation owner thread was invoked from another thread. The
    /// operation was not applied. (That discipline is enforced by the event/lifecycle layer, not by the
    /// result or revision primitives.)
    /// </summary>
    OwnerThreadViolation = 19,
}
