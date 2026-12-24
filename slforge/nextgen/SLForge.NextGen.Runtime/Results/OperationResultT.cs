using System;
using System.Collections.Generic;

namespace SLForge.NextGen.Runtime.Results;

/// <summary>
/// A non-throwing result that carries a typed success payload.
/// </summary>
/// <typeparam name="T">The success payload type.</typeparam>
/// <remarks>
/// <para>
/// <see cref="Value"/> is meaningful only when <see cref="IsSuccess"/> is <see langword="true"/>
/// (status <see cref="OperationStatus.Applied"/> or <see cref="OperationStatus.Duplicate"/>). A failure
/// is a different outcome: it carries a typed <see cref="OperationError"/> and no payload
/// (<see cref="HasValue"/> is <see langword="false"/>). This is a deliberate contract: failures never
/// carry a success payload, so a caller that ignores <see cref="IsSuccess"/> cannot accidentally consume
/// a stale success value.
/// </para>
/// <para>
/// If a non-success outcome needs structured data (for example a cancelled damage dispatch that still
/// reports handler decisions), use <see cref="OperationOutcome{T}"/> instead; it separates "typed
/// outcome value" from "success".
/// </para>
/// <para>Instances are immutable and safe to cache and share across threads.</para>
/// </remarks>
public sealed class OperationResult<T> : IEquatable<OperationResult<T>>
{
    private readonly T? _value;

    private OperationResult(OperationStatus status, T? value, OperationError? error)
    {
        Status = status;
        _value = value;
        Error = error;
    }

    /// <summary>The outcome class of the operation.</summary>
    public OperationStatus Status { get; }

    /// <summary><see langword="true"/> when the operation succeeded (status is Applied or Duplicate).</summary>
    public bool IsSuccess => Error is null;

    /// <summary><see langword="true"/> when the operation failed.</summary>
    public bool IsFailure => Error is not null;

    /// <summary>
    /// <see langword="true"/> when a success payload is present. Always equal to
    /// <see cref="IsSuccess"/>; a failure never has a payload.
    /// </summary>
    public bool HasValue => IsSuccess;

    /// <summary>The typed success payload.</summary>
    /// <exception cref="InvalidOperationException">The result is a failure and has no payload.</exception>
    public T Value => IsSuccess
        ? _value!
        : throw new InvalidOperationException(
            $"OperationResult<{typeof(T).Name}> is a failure ({Status}: {Error}); it has no success payload.");

    /// <summary>The typed error for a failure; <see langword="null"/> on success.</summary>
    public OperationError? Error { get; }

    /// <summary>
    /// Creates a success result carrying <paramref name="value"/>.
    /// </summary>
    /// <param name="value">The success payload. A <see langword="null"/> payload is allowed for
    /// reference types.</param>
    /// <param name="status">Either <see cref="OperationStatus.Applied"/> (default) or
    /// <see cref="OperationStatus.Duplicate"/>.</param>
    /// <exception cref="ArgumentException"><paramref name="status"/> is not a success status.</exception>
    public static OperationResult<T> Success(T value, OperationStatus status = OperationStatus.Applied)
    {
        if (status is not (OperationStatus.Applied or OperationStatus.Duplicate))
        {
            throw new ArgumentException(
                $"Status {status} is not a success status. Use Failure(status, error) instead.",
                nameof(status));
        }

        return new OperationResult<T>(status, value, null);
    }

    /// <summary>
    /// Creates a failure result with no payload. A <see langword="null"/> error is replaced by a default
    /// typed error derived from <paramref name="status"/>.
    /// </summary>
    /// <exception cref="ArgumentException"><paramref name="status"/> is a success status.</exception>
    public static OperationResult<T> Failure(OperationStatus status, OperationError? error = null)
    {
        if (status is OperationStatus.Applied or OperationStatus.Duplicate)
        {
            throw new ArgumentException(
                $"Status {status} is a success status. Use Success(value, status) instead.",
                nameof(status));
        }

        return new OperationResult<T>(status, default, error ?? OperationError.FromStatus(status));
    }

    /// <summary>Returns the success payload when present; otherwise <paramref name="fallback"/>.</summary>
    public T ValueOr(T fallback) => IsSuccess ? _value! : fallback;

    /// <inheritdoc />
    public bool Equals(OperationResult<T>? other)
    {
        if (other is null || Status != other.Status || !Equals(Error, other.Error))
        {
            return false;
        }

        if (!IsSuccess)
        {
            return true;
        }

        return EqualityComparer<T>.Default.Equals(_value!, other._value!);
    }

    /// <inheritdoc />
    public override bool Equals(object? obj) => obj is OperationResult<T> other && Equals(other);

    /// <inheritdoc />
    public override int GetHashCode()
    {
        return IsSuccess
            ? HashCode.Combine(Status, _value)
            : HashCode.Combine(Status, Error);
    }

    /// <inheritdoc />
    public override string ToString()
    {
        return IsSuccess ? $"{Status}: {_value}" : $"{Status}: {Error}";
    }
}
