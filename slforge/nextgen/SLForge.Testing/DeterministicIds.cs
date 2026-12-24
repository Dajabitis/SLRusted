using System;
using System.Globalization;

namespace SLForge.Testing;

/// <summary>
/// Deterministic, scenario-scoped correlation ids. A scenario creates one source
/// and asks it for the next id of a kind, so event and damage ids are stable across
/// runs and easy to correlate in assertions. The sequence is monotonic and never
/// uses the clock, random state or process state. It is not thread-safe and is
/// intended for single-threaded deterministic tests.
/// </summary>
public sealed class DeterministicIds
{
    private readonly string _prefix;
    private long _next;

    /// <summary>Creates a source whose ids start with <paramref name="prefix"/>.</summary>
    public DeterministicIds(string prefix = "test")
    {
        if (string.IsNullOrWhiteSpace(prefix))
        {
            throw new ArgumentException("An id prefix is required.", nameof(prefix));
        }

        _prefix = prefix;
    }

    /// <summary>Number of ids handed out so far.</summary>
    public long Count => _next;

    /// <summary>Returns the next numeric id (1, 2, 3, ...).</summary>
    public long NextNumber() => ++_next;

    /// <summary>Returns ids shaped <c>prefix-kind-NNNN</c> for the given kind.</summary>
    public string Next(string kind)
    {
        if (string.IsNullOrWhiteSpace(kind))
        {
            throw new ArgumentException("An id kind is required.", nameof(kind));
        }

        long number = NextNumber();
        return string.Create(
            CultureInfo.InvariantCulture,
            $"{_prefix}-{kind}-{number:D4}");
    }
}
