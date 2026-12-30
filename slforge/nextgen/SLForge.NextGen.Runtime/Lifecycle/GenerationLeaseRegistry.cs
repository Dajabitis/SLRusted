using System;
using System.Collections.Generic;
using System.Threading;

namespace SLForge.NextGen.Runtime.Lifecycle;

/// <summary>
/// The generation-owned registration ledger. Every subscription and timer is
/// entered here at registration time and leaves either when its own lease is
/// disposed or when the generation unloads. Unload revokes the whole ledger in
/// reverse registration order.
/// </summary>
/// <remarks>
/// Thread model: membership and state are guarded by a private lock that is only
/// ever held for O(1) bookkeeping and never across a callback. Revoke actions run
/// on the caller's thread outside the lock, so a revoke action may safely touch
/// the registry (dispose sibling leases, enrol new leases). The registry is safe
/// to use from any thread. A revoke action that throws is recorded in
/// <see cref="LastRevokeError"/> and does not stop the remaining revocations.
/// Lifetime limit: a lease that an owner never disposes stays in the ledger until
/// unload; the ledger has no size bound because it is the plugin's own state.
/// </remarks>
public sealed class GenerationLeaseRegistry : IDisposable
{
    private readonly object _gate = new();
    private readonly Dictionary<GenerationLease, LinkedListNode<GenerationLease>> _live = new();
    private readonly LinkedList<GenerationLease> _order = new();
    private State _state;
    private Exception? _lastRevokeError;

    public GenerationLeaseRegistry(GenerationId generation)
    {
        if (generation.IsNone)
        {
            throw new ArgumentException("A lease registry requires a concrete generation id.", nameof(generation));
        }

        Generation = generation;
    }

    private enum State
    {
        Open = 0,
        Revoking = 1,
        Revoked = 2
    }

    /// <summary>Generation that owns this registry.</summary>
    public GenerationId Generation { get; }

    /// <summary>True until revocation starts.</summary>
    public bool IsOpen
    {
        get
        {
            lock (_gate)
            {
                return _state == State.Open;
            }
        }
    }

    /// <summary>True once revocation has completed; no lease can be added afterwards.</summary>
    public bool IsRevoked
    {
        get
        {
            lock (_gate)
            {
                return _state == State.Revoked;
            }
        }
    }

    /// <summary>Number of leases currently tracked (live and not yet revoked).</summary>
    public int Count
    {
        get
        {
            lock (_gate)
            {
                return _live.Count;
            }
        }
    }

    /// <summary>Number of lease revocations attempted, including revoked-on-enrolment races.</summary>
    public long RevocationCount { get; private set; }

    /// <summary>First exception thrown by a revoke action during the last revoke pass, if any.</summary>
    public Exception? LastRevokeError
    {
        get
        {
            lock (_gate)
            {
                return _lastRevokeError;
            }
        }
    }

    /// <summary>
    /// Creates a lease over <paramref name="revoke"/>. The action runs exactly once,
    /// either on the owner's <see cref="GenerationLease.Dispose"/> or when the
    /// registry is revoked. If the registry is already revoked, the action runs
    /// immediately and the returned lease is already revoked.
    /// </summary>
    public GenerationLease Register(string kind, Action revoke)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(kind);
        ArgumentNullException.ThrowIfNull(revoke);
        return new GenerationLease(this, Generation, kind, revoke);
    }

    /// <summary>Revokes every live lease in reverse registration order. Idempotent.</summary>
    public void RevokeAll()
    {
        List<GenerationLease> snapshot;
        lock (_gate)
        {
            if (_state != State.Open)
            {
                return;
            }

            _state = State.Revoking;
            snapshot = new List<GenerationLease>(_order.Count);
            for (var node = _order.Last; node is not null; node = node.Previous)
            {
                snapshot.Add(node.Value);
            }

            _order.Clear();
            _live.Clear();
        }

        Exception? firstError = null;
        foreach (var lease in snapshot)
        {
            try
            {
                lease.RevokeFromRegistry(GenerationLeaseRevokeReason.GenerationUnloaded);
                RevocationCount++;
            }
            catch (Exception ex)
            {
                firstError ??= ex;
            }
        }

        lock (_gate)
        {
            _lastRevokeError = firstError;
            _state = State.Revoked;
        }
    }

    /// <summary>Alias for <see cref="RevokeAll"/> (a registry is itself disposable).</summary>
    public void Dispose() => RevokeAll();

    internal bool TryTrack(GenerationLease lease)
    {
        lock (_gate)
        {
            if (_state != State.Open)
            {
                return false;
            }

            if (_live.ContainsKey(lease))
            {
                return true;
            }

            _live.Add(lease, _order.AddLast(lease));
            return true;
        }
    }

    internal void Untrack(GenerationLease lease)
    {
        lock (_gate)
        {
            if (_live.Remove(lease, out var node))
            {
                _order.Remove(node);
            }
        }
    }
}
