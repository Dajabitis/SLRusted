using System;
using System.Threading;

namespace SLForge.NextGen.Runtime.Lifecycle;

/// <summary>How a lease ended.</summary>
public enum GenerationLeaseRevokeReason
{
    /// <summary>The owner disposed the lease explicitly.</summary>
    DisposedByOwner = 0,

    /// <summary>The generation was unloaded and revoked every remaining lease.</summary>
    GenerationUnloaded = 1
}

/// <summary>
/// A disposable handle that binds one registration (a subscription, a timer, a
/// command buffer, ...) to a generation. Disposing the lease revokes the owned
/// resource; unloading the generation revokes every live lease. The lease is
/// idempotent and safe to dispose from any thread; the registered revoke action
/// runs exactly once, on the caller's thread, outside the registry lock.
/// </summary>
public sealed class GenerationLease : IDisposable
{
    private readonly GenerationLeaseRegistry? _registry;
    private readonly GenerationId _generation;
    private readonly Action? _revoke;
    private readonly Action<GenerationLease>? _onRevoked;
    private readonly string _kind;
    private int _revoked;
    private int _reason;

    // Lease with no backing resource: a valid no-op handle (useful for reply-only
    // subscriptions that carry no per-generation state). GenerationId.None means
    // the lease is not bound to any generation and never gets auto-revoked.
    internal GenerationLease(string kind, GenerationId generation, Action? revoke, Action<GenerationLease>? onRevoked)
    {
        _kind = kind;
        _generation = generation;
        _revoke = revoke;
        _onRevoked = onRevoked;
        _onRevoked?.Invoke(this);
    }

    internal GenerationLease(GenerationLeaseRegistry registry, GenerationId generation, string kind, Action revoke)
    {
        _registry = registry;
        _generation = generation;
        _kind = kind;
        _revoke = revoke;
        _onRevoked = null;
        if (!registry.TryTrack(this))
        {
            // The generation died between capture and registration: revoke
            // immediately so the resource is never left dangling.
            RevokeFromRegistry(GenerationLeaseRevokeReason.GenerationUnloaded);
        }
    }

    /// <summary>Generation that owns the lease; <see cref="GenerationId.None"/> for unbound leases.</summary>
    public GenerationId Generation => _generation;

    /// <summary>Human-readable kind of the owned resource ("subscription", "timer", ...).</summary>
    public string Kind => _kind;

    /// <summary>True once the lease has been revoked by either path.</summary>
    public bool IsRevoked => Volatile.Read(ref _revoked) != 0;

    /// <summary>Reason of revocation; meaningful only when <see cref="IsRevoked"/> is true.</summary>
    public GenerationLeaseRevokeReason? RevokeReason =>
        IsRevoked ? (GenerationLeaseRevokeReason)Volatile.Read(ref _reason) : null;

    /// <summary>Revokes the owned resource. Idempotent; safe from any thread.</summary>
    public void Dispose()
    {
        if (Interlocked.Exchange(ref _revoked, 1) != 0)
        {
            return;
        }

        Volatile.Write(ref _reason, (int)GenerationLeaseRevokeReason.DisposedByOwner);
        RunRevoke();
    }

    internal void RevokeFromRegistry(GenerationLeaseRevokeReason reason)
    {
        if (Interlocked.Exchange(ref _revoked, 1) != 0)
        {
            return;
        }

        Volatile.Write(ref _reason, (int)reason);
        RunRevoke();
    }

    private void RunRevoke()
    {
        _registry?.Untrack(this);
        try
        {
            _revoke?.Invoke();
        }
        finally
        {
            _onRevoked?.Invoke(this);
        }
    }

    public override string ToString() =>
        $"{_kind} lease on {_generation} ({(IsRevoked ? "revoked" : "live")})";
}
