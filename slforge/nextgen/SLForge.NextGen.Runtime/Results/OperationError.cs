using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Globalization;
using System.Linq;
using SLForge.NextGen.Runtime.Revisions;

namespace SLForge.NextGen.Runtime.Results;

/// <summary>
/// An immutable, typed description of why an operation did not succeed.
/// </summary>
/// <remarks>
/// <para>
/// An <see cref="OperationError"/> never carries a success payload and is never thrown. Diagnostics
/// details use a stable, string-keyed map so the event pipeline can attach context (damage id, cancel
/// reason, handler faults, entity id) without changing this type's shape. Keys are case-sensitive.
/// </para>
/// <para>
/// Creation is exception-free for all valid inputs. Only <see cref="Create"/> with a <see cref="Code"/>
/// of <see cref="ErrorCode.None"/> is rejected, because a failure must describe an actual error.
/// </para>
/// </remarks>
public sealed class OperationError : IEquatable<OperationError>
{
    private static readonly IReadOnlyDictionary<string, string> EmptyDetails =
        new ReadOnlyDictionary<string, string>(new Dictionary<string, string>(StringComparer.Ordinal));

    private OperationError(
        ErrorCode code,
        string message,
        IReadOnlyDictionary<string, string>? details,
        RevisionPrecondition? revision)
    {
        Code = code;
        Message = message;
        Details = details ?? EmptyDetails;
        Revision = revision;
    }

    /// <summary>The typed error code.</summary>
    public ErrorCode Code { get; }

    /// <summary>A human-readable description. Always non-empty.</summary>
    public string Message { get; }

    /// <summary>Additional diagnostics. Never <see langword="null"/>; may be empty.</summary>
    public IReadOnlyDictionary<string, string> Details { get; }

    /// <summary>
    /// Revision context when the error is revision-related (expected and actual revisions); otherwise
    /// <see langword="null"/>.
    /// </summary>
    public RevisionPrecondition? Revision { get; }

    /// <summary>
    /// Creates a typed error. Details are defensively copied; <see langword="null"/> values are stored
    /// as the empty string so the map never contains null.
    /// </summary>
    /// <param name="code">A non-<see cref="ErrorCode.None"/> error code.</param>
    /// <param name="message">A human-readable description; blank values are replaced by a default.</param>
    /// <param name="details">Optional diagnostics.</param>
    /// <exception cref="ArgumentOutOfRangeException"><paramref name="code"/> is <see cref="ErrorCode.None"/>.</exception>
    public static OperationError Create(
        ErrorCode code,
        string? message = null,
        IReadOnlyDictionary<string, string>? details = null)
    {
        if (code == ErrorCode.None)
        {
            throw new ArgumentOutOfRangeException(nameof(code), code, "A failure error code cannot be None.");
        }

        return new OperationError(code, NormalizeMessage(code, message), CopyDetails(details), revision: null);
    }

    /// <summary>Creates an error with a single diagnostics entry.</summary>
    public static OperationError Create(ErrorCode code, string? message, string detailKey, string? detailValue)
    {
        if (string.IsNullOrEmpty(detailKey))
        {
            return Create(code, message, details: null);
        }

        var details = new Dictionary<string, string>(1, StringComparer.Ordinal)
        {
            [detailKey] = detailValue ?? string.Empty,
        };
        return Create(code, message, details);
    }

    /// <summary>
    /// Creates a <see cref="ErrorCode.RevisionMismatch"/> error that records the expected and actual
    /// revisions both as typed properties and as <c>expectedRevision</c> / <c>actualRevision</c> details.
    /// </summary>
    public static OperationError RevisionMismatch(Revision expected, Revision actual, string? message = null)
    {
        var details = new Dictionary<string, string>(2, StringComparer.Ordinal)
        {
            ["expectedRevision"] = expected.Value.ToString(CultureInfo.InvariantCulture),
            ["actualRevision"] = actual.Value.ToString(CultureInfo.InvariantCulture),
        };

        return new OperationError(
            ErrorCode.RevisionMismatch,
            message ?? $"Revision mismatch: expected {expected}, actual {actual}.",
            new ReadOnlyDictionary<string, string>(details),
            RevisionPrecondition.Exact(expected));
    }

    /// <summary>Creates an <see cref="ErrorCode.StaleEntity"/> error.</summary>
    public static OperationError Stale(string? message = null, IReadOnlyDictionary<string, string>? details = null)
        => Create(ErrorCode.StaleEntity, message ?? "The target entity is stale or no longer owned by this generation.", details);

    /// <summary>Creates an <see cref="ErrorCode.EntityNotFound"/> error.</summary>
    public static OperationError NotFound(string? message = null, IReadOnlyDictionary<string, string>? details = null)
        => Create(ErrorCode.EntityNotFound, message ?? "The target entity was not found.", details);

    /// <summary>Creates an <see cref="ErrorCode.ValidationFailed"/> error.</summary>
    public static OperationError ValidationFailed(string? message = null, IReadOnlyDictionary<string, string>? details = null)
        => Create(ErrorCode.ValidationFailed, message ?? "Validation failed.", details);

    /// <summary>Creates an <see cref="ErrorCode.InvalidCommand"/> error.</summary>
    public static OperationError InvalidCommand(string? message = null, IReadOnlyDictionary<string, string>? details = null)
        => Create(ErrorCode.InvalidCommand, message ?? "The command is invalid.", details);

    /// <summary>
    /// Creates a default typed error for a failure status. This is the error installed when a failure
    /// result is created without one, so every failure always carries a typed error.
    /// </summary>
    public static OperationError FromStatus(OperationStatus status, string? message = null)
    {
        ErrorCode code = OperationStatusMap.ToErrorCode(status);
        if (code == ErrorCode.None)
        {
            code = ErrorCode.Rejected;
        }

        return Create(code, message);
    }

    /// <summary>Creates an <see cref="ErrorCode.Expired"/> error.</summary>
    public static OperationError Expired(string? message = null, IReadOnlyDictionary<string, string>? details = null)
        => Create(ErrorCode.Expired, message ?? "The round or generation is no longer current.", details);

    /// <summary>Returns a copy of this error with the supplied detail entries merged in (existing keys
    /// are replaced). Useful for layering pipeline diagnostics onto a base error.</summary>
    public OperationError WithDetails(IReadOnlyDictionary<string, string>? details)
    {
        if (details is null || details.Count == 0)
        {
            return this;
        }

        var merged = new Dictionary<string, string>(Details, StringComparer.Ordinal);
        foreach (KeyValuePair<string, string> pair in details)
        {
            merged[pair.Key] = pair.Value ?? string.Empty;
        }

        return new OperationError(Code, Message, new ReadOnlyDictionary<string, string>(merged), Revision);
    }

    /// <summary>Returns a copy of this error with one additional diagnostic entry.</summary>
    public OperationError WithDetail(string key, string? value)
    {
        if (string.IsNullOrEmpty(key))
        {
            return this;
        }

        var merged = new Dictionary<string, string>(Details, StringComparer.Ordinal)
        {
            [key] = value ?? string.Empty,
        };

        return new OperationError(Code, Message, new ReadOnlyDictionary<string, string>(merged), Revision);
    }

    private static string NormalizeMessage(ErrorCode code, string? message)
    {
        return string.IsNullOrWhiteSpace(message) ? $"Operation failed with {code}." : message;
    }

    private static IReadOnlyDictionary<string, string> CopyDetails(IReadOnlyDictionary<string, string>? details)
    {
        if (details is null || details.Count == 0)
        {
            return EmptyDetails;
        }

        var copy = new Dictionary<string, string>(details.Count, StringComparer.Ordinal);
        foreach (KeyValuePair<string, string> pair in details)
        {
            copy[pair.Key] = pair.Value ?? string.Empty;
        }

        return new ReadOnlyDictionary<string, string>(copy);
    }

    /// <inheritdoc />
    public bool Equals(OperationError? other)
    {
        if (ReferenceEquals(this, other))
        {
            return true;
        }

        if (other is null || Code != other.Code || !string.Equals(Message, other.Message, StringComparison.Ordinal) ||
            !Nullable.Equals(Revision, other.Revision) || Details.Count != other.Details.Count)
        {
            return false;
        }

        foreach (KeyValuePair<string, string> pair in Details)
        {
            if (!other.Details.TryGetValue(pair.Key, out string? otherValue) ||
                !string.Equals(pair.Value, otherValue, StringComparison.Ordinal))
            {
                return false;
            }
        }

        return true;
    }

    /// <inheritdoc />
    public override bool Equals(object? obj) => obj is OperationError other && Equals(other);

    /// <inheritdoc />
    public override int GetHashCode()
    {
        var hash = new HashCode();
        hash.Add(Code);
        hash.Add(Message, StringComparer.Ordinal);
        hash.Add(Revision);
        foreach (KeyValuePair<string, string> pair in Details.OrderBy(static p => p.Key, StringComparer.Ordinal))
        {
            hash.Add(pair.Key, StringComparer.Ordinal);
            hash.Add(pair.Value, StringComparer.Ordinal);
        }

        return hash.ToHashCode();
    }

    /// <inheritdoc />
    public override string ToString()
    {
        return Details.Count == 0 ? $"{Code}: {Message}" : $"{Code}: {Message} ({Details.Count} details)";
    }
}
