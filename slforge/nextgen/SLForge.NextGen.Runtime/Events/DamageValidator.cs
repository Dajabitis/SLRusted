using System;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Revisions;

namespace SLForge.NextGen.Runtime.Events;

/// <summary>Why a damage action failed pre-commit invariant validation.</summary>
public enum DamageInvariantFailure
{
    /// <summary>All invariants hold.</summary>
    None = 0,

    /// <summary>No live entity currently occupies the victim id.</summary>
    EntityNotFound = 1,

    /// <summary>The victim slot has been reused; the request's generation is stale.</summary>
    StaleEntity = 2,

    /// <summary>The victim is no longer alive.</summary>
    VictimDead = 3,

    /// <summary>The request targets a round epoch that is no longer current.</summary>
    RoundExpired = 4,

    /// <summary>The observed revision does not satisfy the revision precondition.</summary>
    RevisionMismatch = 5,

    /// <summary>The final amount is NaN, infinite, negative, or above the configured maximum.</summary>
    InvalidAmount = 6,

    /// <summary>The final damage type is missing or too long.</summary>
    InvalidDamageType = 7
}

/// <summary>Result of pre-commit invariant validation.</summary>
public sealed class DamageValidationResult
{
    private DamageValidationResult(DamageInvariantFailure failure, string? message)
    {
        Failure = failure;
        Message = message;
    }

    /// <summary>True when the action may be committed.</summary>
    public bool IsValid => Failure == DamageInvariantFailure.None;

    /// <summary>The failed invariant, or <see cref="DamageInvariantFailure.None"/>.</summary>
    public DamageInvariantFailure Failure { get; }

    /// <summary>Human-readable explanation, null when valid.</summary>
    public string? Message { get; }

    internal static DamageValidationResult Valid() => new(DamageInvariantFailure.None, null);

    internal static DamageValidationResult Invalid(DamageInvariantFailure failure, string message) =>
        new(failure, message);
}

/// <summary>
/// Pre-commit invariant checks for the damage pipeline. Validation runs after
/// pre-handlers and before the world commit, on the final amount and type. The
/// world's atomic commit repeats the authoritative checks, so this validator is a
/// fail-fast gate that also gives callers a precise typed rejection.
/// </summary>
public sealed class DamageValidator
{
    /// <summary>Inclusive upper bound for a single damage amount. Defaults to 1,000,000.</summary>
    public double MaxDamageAmount { get; init; } = 1_000_000d;

    /// <summary>Inclusive maximum length of the damage type label. Defaults to 128.</summary>
    public int MaxDamageTypeLength { get; init; } = 128;

    /// <summary>
    /// Validates the final damage values against the current victim snapshot.
    /// </summary>
    /// <param name="request">The original game-action request.</param>
    /// <param name="amount">The final amount after pre-handlers.</param>
    /// <param name="damageType">The final damage type after pre-handlers.</param>
    /// <param name="snapshot">The current victim snapshot, re-read after pre-handlers.</param>
    /// <param name="effectiveExpectedRevision">
    /// The revision the action is committed against. The pipeline passes the explicit
    /// <see cref="DamageRequest.ExpectedRevision"/> when present, otherwise the revision
    /// captured at admission (before pre-handlers ran), so a handler that mutates world
    /// state cannot slip a stale commit through. When null, the request's explicit
    /// revision is used, or the snapshot revision when the request has none.
    /// </param>
    /// <param name="effectiveExpectedRoundEpoch">
    /// The round epoch the action is committed into. The pipeline passes the explicit
    /// <see cref="DamageRequest.ExpectedRoundEpoch"/> when present, otherwise the epoch
    /// captured at admission, so an action that started in one round cannot commit after
    /// a pre-handler or concurrent actor advanced the world to another round. When null,
    /// the request's explicit epoch is used (and no epoch check runs if it has none).
    /// </param>
    public DamageValidationResult Validate(
        DamageRequest request,
        double amount,
        string damageType,
        DamageSnapshot? snapshot,
        Revision? effectiveExpectedRevision = null,
        long? effectiveExpectedRoundEpoch = null)
    {
        ArgumentNullException.ThrowIfNull(request);

        if (snapshot is null)
        {
            return DamageValidationResult.Invalid(
                DamageInvariantFailure.EntityNotFound,
                $"Victim {request.Victim.Value} does not exist.");
        }

        if (snapshot.Generation != request.VictimGeneration)
        {
            return DamageValidationResult.Invalid(
                DamageInvariantFailure.StaleEntity,
                $"Victim {request.Victim.Value} is at generation {snapshot.Generation}, " +
                $"but the action was produced for generation {request.VictimGeneration}.");
        }

        if (!snapshot.IsAlive)
        {
            return DamageValidationResult.Invalid(
                DamageInvariantFailure.VictimDead,
                $"Victim {request.Victim.Value} at generation {snapshot.Generation} is not alive.");
        }

        var expectedRoundEpoch = effectiveExpectedRoundEpoch ?? request.ExpectedRoundEpoch;
        if (expectedRoundEpoch.HasValue && snapshot.RoundEpoch != expectedRoundEpoch.Value)
        {
            return DamageValidationResult.Invalid(
                DamageInvariantFailure.RoundExpired,
                $"Victim {request.Victim.Value} is in round epoch {snapshot.RoundEpoch}, " +
                $"but the action targets round epoch {expectedRoundEpoch.Value}.");
        }

        var expectedRevision = effectiveExpectedRevision ?? request.ExpectedRevision ?? snapshot.Revision;
        if (snapshot.Revision != expectedRevision)
        {
            return DamageValidationResult.Invalid(
                DamageInvariantFailure.RevisionMismatch,
                $"Victim {request.Victim.Value} is at revision {snapshot.Revision.Value}, " +
                $"but revision {expectedRevision.Value} was expected.");
        }

        // Finite, non-negative and bounded. Zero is a valid (revisioned) no-op commit;
        // handlers veto with IsAllowed = false, not with a zero amount.
        if (double.IsNaN(amount) || double.IsInfinity(amount) || amount < 0d || amount > MaxDamageAmount)
        {
            return DamageValidationResult.Invalid(
                DamageInvariantFailure.InvalidAmount,
                $"Damage amount {amount} must be a finite value in [0, {MaxDamageAmount}]. " +
                "Use cancellation to veto damage instead of a negative amount.");
        }

        if (string.IsNullOrWhiteSpace(damageType) || damageType.Length > MaxDamageTypeLength)
        {
            return DamageValidationResult.Invalid(
                DamageInvariantFailure.InvalidDamageType,
                $"Damage type must be non-empty and at most {MaxDamageTypeLength} characters.");
        }

        return DamageValidationResult.Valid();
    }
}
