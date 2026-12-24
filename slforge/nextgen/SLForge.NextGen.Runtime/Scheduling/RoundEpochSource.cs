using System;
using System.Threading;

namespace SLForge.NextGen.Runtime.Scheduling;

/// <summary>
/// Mutable holder of the current <see cref="RoundEpoch"/>. Round end increments
/// the epoch: <see cref="EndRound"/> advances the round counter (the epoch's
/// identity changes) while keeping the server session. <see cref="BeginSession"/>
/// installs a new server session and resets the round counter. Readers get an
/// immutable snapshot, so a captured epoch can be compared for validity.
/// </summary>
public sealed class RoundEpochSource
{
    private readonly object _gate = new();
    private RoundEpoch _current;

    public RoundEpochSource(long initialSession = 0, long initialRound = 0)
    {
        _current = new RoundEpoch(initialRound, initialSession);
    }

    /// <summary>Current epoch snapshot.</summary>
    public RoundEpoch Current
    {
        get
        {
            lock (_gate)
            {
                return _current;
            }
        }
    }

    /// <summary>True when <paramref name="epoch"/> is the current epoch.</summary>
    public bool IsCurrent(RoundEpoch epoch)
    {
        lock (_gate)
        {
            return _current == epoch;
        }
    }

    /// <summary>
    /// Ends the current round: the epoch gets the next round number, so all
    /// deferred work captured for the finished round becomes stale. Returns the
    /// new epoch.
    /// </summary>
    public RoundEpoch EndRound()
    {
        lock (_gate)
        {
            _current = new RoundEpoch(_current.Round + 1, _current.Session);
            return _current;
        }
    }

    /// <summary>
    /// Starts a new server session. The round restarts at zero and the session
    /// id changes; returns the new epoch. <paramref name="session"/> must be
    /// greater than the current session so that prior work cannot become current
    /// again.
    /// </summary>
    public RoundEpoch BeginSession(long session)
    {
        lock (_gate)
        {
            if (session == _current.Session)
            {
                throw new InvalidOperationException(
                    $"Session {session} is already the current server session; use EndRound to advance the round.");
            }

            if (session < _current.Session)
            {
                throw new InvalidOperationException(
                    $"Session {session} is older than the current server session {_current.Session}; sessions are monotonic.");
            }

            _current = new RoundEpoch(0, session);
            return _current;
        }
    }

    /// <summary>
    /// Explicitly installs an epoch. Epochs are ordered lexicographically by
    /// (session, round): moving to an older session, or to an earlier round in
    /// the same session, is rejected. This keeps the epoch monotonic so that work
    /// from the past can never become valid again. Installing the current epoch
    /// again is allowed and changes nothing.
    /// </summary>
    public RoundEpoch Set(RoundEpoch epoch)
    {
        lock (_gate)
        {
            var isOlder = epoch.Session < _current.Session ||
                          (epoch.Session == _current.Session && epoch.Round < _current.Round);
            if (isOlder)
            {
                throw new InvalidOperationException(
                    $"Round epochs are monotonic by (session, round); current is session {_current.Session} round {_current.Round}, requested session {epoch.Session} round {epoch.Round}.");
            }

            _current = epoch;
            return _current;
        }
    }
}
