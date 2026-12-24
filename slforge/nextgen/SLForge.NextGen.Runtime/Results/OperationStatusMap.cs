using System;

namespace SLForge.NextGen.Runtime.Results;

/// <summary>
/// Canonical mapping between <see cref="OperationStatus"/> and <see cref="ErrorCode"/>.
/// </summary>
/// <remarks>
/// <para>
/// The two enums are not one-to-one: several error codes describe the same outcome class
/// (for example <see cref="ErrorCode.GenerationMismatch"/> and <see cref="ErrorCode.RoundMismatch"/>
/// both produce <see cref="OperationStatus.Expired"/>), and some statuses distinguish success
/// (<see cref="OperationStatus.Applied"/> vs <see cref="OperationStatus.Duplicate"/>). This helper is the
/// single source of truth for the mapping so callers do not hand-roll it.
/// </para>
/// <para>
/// Every <see cref="ErrorCode"/> maps to exactly one status, and every failure status maps to a
/// non-<see cref="ErrorCode.None"/> code. Mapping from a status loses the error detail; the status is
/// only an outcome class.
/// </para>
/// </remarks>
public static class OperationStatusMap
{
    /// <summary>
    /// Maps an <see cref="ErrorCode"/> to its outcome class. Returns <see cref="OperationStatus.Applied"/>
    /// for <see cref="ErrorCode.None"/>.
    /// </summary>
    public static OperationStatus ToStatus(ErrorCode code)
    {
        return code switch
        {
            ErrorCode.None => OperationStatus.Applied,
            ErrorCode.EntityNotFound => OperationStatus.NotFound,
            ErrorCode.StaleEntity => OperationStatus.Stale,
            ErrorCode.RevisionMismatch => OperationStatus.RevisionMismatch,
            ErrorCode.ValidationFailed => OperationStatus.ValidationFailed,
            ErrorCode.InvalidCommand => OperationStatus.ValidationFailed,
            ErrorCode.MissingRevision => OperationStatus.ValidationFailed,
            ErrorCode.Cancelled => OperationStatus.Cancelled,
            ErrorCode.Rejected => OperationStatus.Rejected,
            ErrorCode.Expired => OperationStatus.Expired,
            ErrorCode.Unsupported => OperationStatus.Unsupported,
            ErrorCode.AlreadyProcessed => OperationStatus.Duplicate,
            ErrorCode.EntityMismatch => OperationStatus.Rejected,
            ErrorCode.GenerationMismatch => OperationStatus.Expired,
            ErrorCode.RoundMismatch => OperationStatus.Expired,
            ErrorCode.HandlerFault => OperationStatus.Rejected,
            ErrorCode.Disposed => OperationStatus.Rejected,
            ErrorCode.RevisionOverflow => OperationStatus.Rejected,
            ErrorCode.CallbackDepthExceeded => OperationStatus.CallbackDepthExceeded,
            ErrorCode.OwnerThreadViolation => OperationStatus.Rejected,
            _ => throw new ArgumentOutOfRangeException(nameof(code), code, "Unknown error code."),
        };
    }

    /// <summary>
    /// Maps an <see cref="OperationStatus"/> to its default error code. Success statuses map to
    /// <see cref="ErrorCode.None"/> (<see cref="OperationStatus.Applied"/>) or
    /// <see cref="ErrorCode.AlreadyProcessed"/> (<see cref="OperationStatus.Duplicate"/>).
    /// </summary>
    /// <exception cref="ArgumentOutOfRangeException">The status is unknown.</exception>
    public static ErrorCode ToErrorCode(OperationStatus status)
    {
        return status switch
        {
            OperationStatus.Applied => ErrorCode.None,
            OperationStatus.Duplicate => ErrorCode.AlreadyProcessed,
            OperationStatus.Rejected => ErrorCode.Rejected,
            OperationStatus.Cancelled => ErrorCode.Cancelled,
            OperationStatus.Stale => ErrorCode.StaleEntity,
            OperationStatus.RevisionMismatch => ErrorCode.RevisionMismatch,
            OperationStatus.Expired => ErrorCode.Expired,
            OperationStatus.ValidationFailed => ErrorCode.ValidationFailed,
            OperationStatus.Unsupported => ErrorCode.Unsupported,
            OperationStatus.NotFound => ErrorCode.EntityNotFound,
            OperationStatus.CallbackDepthExceeded => ErrorCode.CallbackDepthExceeded,
            _ => throw new ArgumentOutOfRangeException(nameof(status), status, "Unknown operation status."),
        };
    }
}
