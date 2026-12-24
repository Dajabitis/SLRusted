using System;

namespace SLForge.NextGen.Runtime.Scheduling;

/// <summary>
/// Identifies one round of one server session: (round number, server session).
/// Deferred work captured under one epoch is invalid as soon as a new round
/// starts or a new server session is installed, even when the numeric round
/// happens to repeat. This is the value callers pass as the scheduler's epoch.
/// </summary>
public readonly record struct RoundEpoch
{
    public RoundEpoch(long round, long session)
    {
        if (round < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(round), round, "A round number cannot be negative.");
        }

        if (session < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(session), session, "A server session id cannot be negative.");
        }

        Round = round;
        Session = session;
    }

    /// <summary>Round number within the session. Zero is the "no round" default.</summary>
    public long Round { get; }

    /// <summary>Server session identity. Two sessions never share an epoch.</summary>
    public long Session { get; }

    /// <summary>True for the default (uninitialised) value.</summary>
    public bool IsNone => Round == 0 && Session == 0;

    /// <summary>Reconstructs an epoch from its parts (for serialisation); validates like the constructor.</summary>
    public static RoundEpoch FromParts(long round, long session) => new(round, session);

    public override string ToString() => IsNone ? "epoch:none" : $"round {Round} / session {Session}";
}
