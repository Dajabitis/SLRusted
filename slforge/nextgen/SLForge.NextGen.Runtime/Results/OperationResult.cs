using System;

namespace SLForge.NextGen.Runtime.Results;

/// <summary>
/// A non-throwing result without a success payload.
/// </summary>
/// <remarks>
/// <para>
/// A result is either a success (<see cref="OperationStatus.Applied"/> or
/// <see cref="OperationStatus.Duplicate"/>, <see cref="Error"/> is <see langword="null"/>) or a failure
/// (any other status, <see cref="Error"/> is non-<see langword="null"/>). Failures never carry a payload
/// and are never thrown. Callers must inspect <see cref="IsSuccess"/> or <see cref="Error"/> rather than
/// catching exceptions.
/// </para>
/// <para>Instances are immutable and safe to cache and share across threads.</para>
/// </remarks>
public sealed class OperationResult : IEquatable<OperationResult>
{
    private OperationResult(OperationStatus status, OperationError? error)
    {
        Status = status;
        Error = error;
    }

    /// <summary>A successful no-payload result (<see cref="OperationStatus.Applied"/>).</summary>
    public static OperationResult Applied { get; } = new(OperationStatus.Applied, null);

    /// <summary>A successful duplicate-detection result (<see cref="OperationStatus.Duplicate"/>).</summary>
    public static OperationResult Duplicate { get; } = new(OperationStatus.Duplicate, null);

    /// <summary>The outcome class of the operation.</summary>
    public OperationStatus Status { get; }

    /// <summary><see langword="true"/> when the operation succeeded (status is Applied or Duplicate).</summary>
    public bool IsSuccess => Error is null;

    /// <summary><see langword="true"/> when the operation failed.</summary>
    public bool IsFailure => Error is not null;

    /// <summary>The typed error for a failure; <see langword="null"/> on success.</summary>
    public OperationError? Error { get; }

    /// <summary>
    /// Creates a success result. Only <see cref="OperationStatus.Applied"/> and
    /// <see cref="OperationStatus.Duplicate"/> are success statuses.
    /// </summary>
    /// <exception cref="ArgumentException">The status is not a success status.</exception>
    public static OperationResult Success(OperationStatus status = OperationStatus.Applied)
    {
        return status switch
        {
            OperationStatus.Applied => Applied,
            OperationStatus.Duplicate => Duplicate,
            _ => throw new ArgumentException(
                $"Status {status} is not a success status. Use Failure(status, error) instead.",
                nameof(status)),
        };
    }

    /// <summary>
    /// Creates a failure result. A <see langword="null"/> error is replaced by a default typed error
    /// derived from <paramref name="status"/>, so a failure always carries an <see cref="OperationError"/>.
    /// </summary>
    /// <exception cref="ArgumentException"><paramref name="status"/> is a success status.</exception>
    public static OperationResult Failure(OperationStatus status, OperationError? error = null)
    {
        if (status is OperationStatus.Applied or OperationStatus.Duplicate)
        {
            throw new ArgumentException(
                $"Status {status} is a success status. Use Success(status) instead.",
                nameof(status));
        }

        return new OperationResult(status, error ?? OperationError.FromStatus(status));
    }

    /// <inheritdoc />
    public bool Equals(OperationResult? other)
    {
        return other is not null && Status == other.Status && Equals(Error, other.Error);
    }

    /// <inheritdoc />
    public override bool Equals(object? obj) => obj is OperationResult other && Equals(other);

    /// <inheritdoc />
    public override int GetHashCode() => HashCode.Combine(Status, Error);

    /// <inheritdoc />
    public override string ToString()
    {
        return IsSuccess ? $"{Status}" : $"{Status}: {Error}";
    }
}
