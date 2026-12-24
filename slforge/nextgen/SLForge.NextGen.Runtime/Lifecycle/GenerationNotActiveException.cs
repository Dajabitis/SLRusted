using System;

namespace SLForge.NextGen.Runtime.Lifecycle;

/// <summary>
/// Thrown when an operation requires a live, accepting generation but the
/// generation is already draining, disabled or unloaded. Runtime callers that
/// can route the rejection should use the <c>Try*</c> members instead.
/// </summary>
public sealed class GenerationNotActiveException : InvalidOperationException
{
    public GenerationNotActiveException(GenerationId generation, GenerationState state, string operation)
        : base($"Generation {generation} is {state}; '{operation}' is not allowed.")
    {
        Generation = generation;
        State = state;
        Operation = operation;
    }

    public GenerationId Generation { get; }

    public GenerationState State { get; }

    public string Operation { get; }
}
