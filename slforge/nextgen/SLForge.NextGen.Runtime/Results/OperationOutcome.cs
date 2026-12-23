using System;
using System.Collections.Generic;

namespace SLForge.NextGen.Runtime.Results;

/// <summary>
/// A non-throwing outcome that may carry structured data for a non-success status.
/// </summary>
/// <typeparam name="T">The outcome payload type.</typeparam>
/// <remarks>
/// <para>
/// Unlike <see cref="OperationResult{T}"/>, this type separates the typed payload from success semantics:
/// a non-success <see cref="Status"/> (for example <see cref="OperationStatus.Cancelled"/> or
/// <see cref="OperationStatus.ValidationFailed"/>) may still carry a typed <see cref="Value"/> describing
/// what happened (handler decisions, cancellation reasons, and so on). <see cref="IsSuccess"/> is
/// <see langword="true"/> only for <see cref="OperationStatus.Applied"/> and
/// <see cref="OperationStatus.Duplicate"/>, and a success always has a <see langword="null"/>
/// <see cref="Error"/>. Use this type when the event pipeline needs the decision record even though the
/// operation did not apply state; use <see cref="OperationResult{T}"/> for ordinary command results.
/// </para>
/// <para>Instances are immutable and safe to cache and share across threads.</para>
/// </remarks>
public sealed class OperationOutcome<T> : IEquatable<OperationOutcome<T>>
{
    private OperationOutcome(OperationStatus status, T? value, OperationError? error)
    {
        Status = status;
        Value = value;
        Error = error;
    }

    /// <summary>The outcome class.</summary>
    public OperationStatus Status { get; }

    /// <summary>The structured outcome payload; for failures this may be <see langword="null"/>.</summary>
    public T? Value { get; }

    /// <summary>The typed error for a failure; <see langword="null"/> on success.</summary>
    public OperationError? Error { get; }

    /// <summary><see langword="true"/> when the outcome succeeded.</summary>
    public bool IsSuccess => Error is null;

    /// <summary><see langword="true"/> when the outcome failed.</summary>
    public bool IsFailure => Error is not null;

    /// <summary>Creates a success outcome with a payload.</summary>
    public static OperationOutcome<T> Success(T value, OperationStatus status = OperationStatus.Applied)
    {
        if (status is not (OperationStatus.Applied or OperationStatus.Duplicate))
        {
            throw new ArgumentException(
                $"Status {status} is not a success status. Use Failure(status, error, value) instead.",
                nameof(status));
        }

        return new OperationOutcome<T>(status, value, null);
    }

    /// <summary>
    /// Creates a failure outcome, optionally carrying a structured non-success payload in
    /// <paramref name="value"/>. A <see langword="null"/> error is replaced by a default typed error
    /// derived from <paramref name="status"/>.
    /// </summary>
    /// <exception cref="ArgumentException"><paramref name="status"/> is a success status.</exception>
    public static OperationOutcome<T> Failure(OperationStatus status, OperationError? error = null, T? value = default)
    {
        if (status is OperationStatus.Applied or OperationStatus.Duplicate)
        {
            throw new ArgumentException(
                $"Status {status} is a success status. Use Success(value, status) instead.",
                nameof(status));
        }

        return new OperationOutcome<T>(status, value, error ?? OperationError.FromStatus(status));
    }

    /// <inheritdoc />
    public bool Equals(OperationOutcome<T>? other)
    {
        return other is not null && Status == other.Status && Equals(Error, other.Error) &&
               EqualityComparer<T>.Default.Equals(Value!, other.Value!);
    }

    /// <inheritdoc />
    public override bool Equals(object? obj) => obj is OperationOutcome<T> other && Equals(other);

    /// <inheritdoc />
    public override int GetHashCode() => HashCode.Combine(Status, Value, Error);

    /// <inheritdoc />
    public override string ToString()
    {
        return IsSuccess ? $"{Status}: {Value}" : $"{Status}: {Error}";
    }
}
