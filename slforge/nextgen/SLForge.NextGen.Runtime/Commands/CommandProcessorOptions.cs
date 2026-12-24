using System;

namespace SLForge.NextGen.Runtime.Commands;

/// <summary>
/// Configuration for <see cref="CommandProcessor{TCommand, TResult}"/>.
/// </summary>
/// <remarks>
/// Immutable. All values are optional: with defaults the processor performs envelope validation and
/// bounded idempotent caching only, and accepts commands from any generation. Supplying
/// <see cref="GenerationId"/> and/or <see cref="RoundEpoch"/> (or calling
/// <see cref="CommandProcessor{TCommand, TResult}.BeginGeneration"/>) scopes processing to the current
/// generation/round.
/// </remarks>
public sealed class CommandProcessorOptions
{
    /// <summary>Creates processor options.</summary>
    /// <param name="capacity">Maximum number of cached command results (LRU). Must be at least 1.</param>
    /// <param name="generationId">Optional initial generation to accept. Blank is rejected.</param>
    /// <param name="roundEpoch">Optional initial round epoch. Negative is rejected.</param>
    /// <param name="ownerThreadId">Optional managed thread id that must call
    /// <see cref="CommandProcessor{TCommand, TResult}.Process"/>; off-thread calls fail with
    /// <see cref="Results.ErrorCode.OwnerThreadViolation"/>.</param>
    public CommandProcessorOptions(
        int capacity = 1024,
        string? generationId = null,
        long? roundEpoch = null,
        int? ownerThreadId = null)
    {
        if (capacity < 1)
        {
            throw new ArgumentOutOfRangeException(nameof(capacity), capacity, "Capacity must be at least 1.");
        }

        if (generationId is not null && string.IsNullOrWhiteSpace(generationId))
        {
            throw new ArgumentException("GenerationId cannot be blank when supplied.", nameof(generationId));
        }

        if (roundEpoch is < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(roundEpoch), roundEpoch, "RoundEpoch must be non-negative.");
        }

        Capacity = capacity;
        GenerationId = generationId;
        RoundEpoch = roundEpoch;
        OwnerThreadId = ownerThreadId;
    }

    /// <summary>Default options: capacity 1024, no generation/round/thread scoping.</summary>
    public static CommandProcessorOptions Default => new();

    /// <summary>Maximum number of cached command results.</summary>
    public int Capacity { get; }

    /// <summary>Initial generation to accept, or <see langword="null"/> for no generation scoping.</summary>
    public string? GenerationId { get; }

    /// <summary>Initial round epoch to accept, or <see langword="null"/> for no round scoping.</summary>
    public long? RoundEpoch { get; }

    /// <summary>Managed thread id that must call <c>Process</c>, or <see langword="null"/> for no check.</summary>
    public int? OwnerThreadId { get; }
}
