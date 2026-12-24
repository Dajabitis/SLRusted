using System;
using System.Collections.Generic;

namespace SLForge.Testing;

/// <summary>
/// Deterministic, invocation-counted fault injection for single-threaded tests.
/// A plan names the 1-based calls on which a callback throws; every other call
/// succeeds. The plan exposes an <see cref="Action"/> for direct subscription and
/// records how many calls happened and how many threw. It never uses randomness,
/// timers or threads.
/// </summary>
public sealed class FaultPlan
{
    private readonly HashSet<int> _failAtCalls;
    private readonly Func<int, Exception> _faultFactory;
    private int _invocations;
    private int _faults;

    /// <summary>Creates a plan that throws on the listed 1-based call numbers.</summary>
    /// <param name="failAtCalls">Calls that throw; each value must be at least 1.</param>
    /// <param name="faultFactory">Builds the exception for a failing call; defaults to <see cref="InvalidOperationException"/>.</param>
    public FaultPlan(IEnumerable<int> failAtCalls, Func<int, Exception>? faultFactory = null)
    {
        ArgumentNullException.ThrowIfNull(failAtCalls);
        _failAtCalls = new HashSet<int>();
        foreach (int call in failAtCalls)
        {
            if (call < 1)
            {
                throw new ArgumentOutOfRangeException(nameof(failAtCalls), call, "Call numbers are 1-based.");
            }

            _failAtCalls.Add(call);
        }

        _faultFactory = faultFactory
            ?? (call => new InvalidOperationException($"injected test fault at call {call}"));
    }

    /// <summary>Total calls seen by this plan.</summary>
    public int Invocations => _invocations;

    /// <summary>Number of calls that threw.</summary>
    public int Faults => _faults;

    /// <summary>A plan that never throws.</summary>
    public static FaultPlan Never() => new(Array.Empty<int>());

    /// <summary>A plan that throws once, on the given 1-based call.</summary>
    public static FaultPlan At(int call, string message = "injected test fault") =>
        new(new[] { call }, failingCall => new InvalidOperationException($"{message} (call {failingCall})"));

    /// <summary>Counts this call and throws when it is one of the planned failing calls.</summary>
    public void Hit()
    {
        _invocations++;
        if (_failAtCalls.Contains(_invocations))
        {
            _faults++;
            throw _faultFactory(_invocations);
        }
    }

    /// <summary>
    /// Returns a callback for a subscription: it counts the call, invokes
    /// <paramref name="onSuccess"/> when the call is meant to succeed, then throws
    /// if this call is planned to fail. Ordering lets tests record side effects of
    /// successful calls without relying on a faulting call's effects.
    /// </summary>
    public Action Callback(Action? onSuccess = null) => () =>
    {
        Hit();
        onSuccess?.Invoke();
    };
}
