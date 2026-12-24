using System;
using System.Collections.Generic;
using SLForge.NextGen.Runtime.Revisions;
using SLForge.NextGen.Runtime.Results;

namespace SLForge.NextGen.Runtime.Commands;

/// <summary>
/// Envelope metadata for a command: identity, generation/round scope, and the expected revision.
/// </summary>
/// <remarks>
/// <para>
/// A command id is the idempotency key. <see cref="GenerationId"/> and <see cref="RoundEpoch"/> bind the
/// command to the generation and logical round that admitted it; <see cref="ExpectedRevision"/> is the
/// compare-and-swap precondition of the target entity (<see cref="RevisionPrecondition.None"/> means
/// unconditional). The envelope is immutable after construction.
/// </para>
/// <para>
/// The constructor does not throw on malformed values so command processing can report a typed failure
/// instead; call <see cref="Validate"/> before dispatching. Values are normalized: <see langword="null"/>
/// ids become the empty string.
/// </para>
/// </remarks>
public class CommandEnvelope
{
    /// <summary>Creates envelope metadata. Null ids are normalized to the empty string.</summary>
    public CommandEnvelope(
        string? commandId,
        string? generationId,
        long roundEpoch,
        RevisionPrecondition expectedRevision)
    {
        CommandId = commandId ?? string.Empty;
        GenerationId = generationId ?? string.Empty;
        RoundEpoch = roundEpoch;
        ExpectedRevision = expectedRevision;
    }

    /// <summary>The unique idempotency key of the command within its generation.</summary>
    public string CommandId { get; }

    /// <summary>The generation that admitted the command.</summary>
    public string GenerationId { get; }

    /// <summary>The logical round epoch that admitted the command. Never negative for a valid command.</summary>
    public long RoundEpoch { get; }

    /// <summary>The revision precondition of the target entity.</summary>
    public RevisionPrecondition ExpectedRevision { get; }

    /// <summary>
    /// Validates the envelope without throwing. On success returns <see cref="OperationResult.Applied"/>;
    /// otherwise a <see cref="OperationStatus.ValidationFailed"/> result whose error code is
    /// <see cref="ErrorCode.InvalidCommand"/>.
    /// </summary>
    public OperationResult Validate()
    {
        return Validate(out OperationError? error)
            ? OperationResult.Applied
            : OperationResult.Failure(OperationStatus.ValidationFailed, error);
    }

    /// <summary>
    /// Validates the envelope without throwing.
    /// </summary>
    /// <param name="error">The typed error on failure; otherwise <see langword="null"/>.</param>
    /// <returns><see langword="true"/> when the envelope is valid.</returns>
    public bool Validate(out OperationError? error)
    {
        if (string.IsNullOrWhiteSpace(CommandId))
        {
            error = OperationError.InvalidCommand(
                "CommandId is required.",
                new Dictionary<string, string>(StringComparer.Ordinal) { ["field"] = nameof(CommandId) });
            return false;
        }

        if (string.IsNullOrWhiteSpace(GenerationId))
        {
            error = OperationError.InvalidCommand(
                "GenerationId is required.",
                new Dictionary<string, string>(StringComparer.Ordinal) { ["field"] = nameof(GenerationId) });
            return false;
        }

        if (RoundEpoch < 0)
        {
            error = OperationError.InvalidCommand(
                "RoundEpoch must be non-negative.",
                new Dictionary<string, string>(StringComparer.Ordinal) { ["field"] = nameof(RoundEpoch) });
            return false;
        }

        error = null;
        return true;
    }
}

/// <summary>
/// A command envelope carrying a typed payload.
/// </summary>
/// <typeparam name="TCommand">The command payload type.</typeparam>
public sealed class CommandEnvelope<TCommand> : CommandEnvelope
{
    /// <summary>Creates a command envelope with a payload.</summary>
    public CommandEnvelope(
        string? commandId,
        string? generationId,
        long roundEpoch,
        RevisionPrecondition expectedRevision,
        TCommand payload)
        : base(commandId, generationId, roundEpoch, expectedRevision)
    {
        Payload = payload;
    }

    /// <summary>The command payload. The processor does not inspect it; handlers own validation.</summary>
    public TCommand Payload { get; }
}
