namespace SLForge.NextGen.Runtime.Results;

/// <summary>
/// Outcome class of an operation or command.
/// </summary>
/// <remarks>
/// <para>
/// <see cref="Applied"/> and <see cref="Duplicate"/> are the only success statuses. Every other value
/// represents a non-success outcome that must carry a typed <see cref="OperationError"/>.
/// </para>
/// <para>
/// The distinction between <see cref="Stale"/> and <see cref="RevisionMismatch"/> is intentional:
/// <see cref="Stale"/> means the target entity itself is stale, invalidated, or no longer owned by the
/// current generation (for example a reused instance id); <see cref="RevisionMismatch"/> means the entity
/// is still valid but the caller's <see cref="Revisions.RevisionPrecondition"/> did not match its current
/// revision. Both leave state untouched.
/// </para>
/// </remarks>
public enum OperationStatus
{
    /// <summary>The operation changed state (or produced a result) exactly once.</summary>
    Applied = 0,

    /// <summary>The operation was rejected by a rule or precondition; state was not changed.</summary>
    Rejected = 1,

    /// <summary>A handler cancelled the operation (for example a BeforeDamage cancellation); state was not changed.</summary>
    Cancelled = 2,

    /// <summary>The target entity is stale, invalidated, or not owned by the current generation.</summary>
    Stale = 3,

    /// <summary>The supplied expected revision did not match the entity's current revision; state was not changed.</summary>
    RevisionMismatch = 4,

    /// <summary>The round or generation that admitted the command is no longer current (round ended, generation closed).</summary>
    Expired = 5,

    /// <summary>Input or payload validation failed; state was not changed.</summary>
    ValidationFailed = 6,

    /// <summary>The command or operation is not supported in this runtime/generation.</summary>
    Unsupported = 7,

    /// <summary>The targeted entity could not be found.</summary>
    NotFound = 8,

    /// <summary>
    /// The command id was already processed. The original result is returned; the command was not
    /// applied again. Used by <see cref="Commands.CommandProcessor"/> duplicate detection.
    /// </summary>
    Duplicate = 9,

    /// <summary>
    /// A callback/dispatch exceeded the pipeline depth limit (AC-PRE-05) before dispatch. Nothing was
    /// committed and no post-dispatch notification was emitted. No state was changed.
    /// </summary>
    CallbackDepthExceeded = 10,
}
