using System;
using System.Threading;
using SLForge.NextGen.Contracts;

namespace SLForge.NextGen.Runtime.Events;

/// <summary>
/// Handle for one handler registration. Disposing the handle revokes exactly that
/// registration; it is safe to dispose more than once and from any thread.
/// A handle belongs to the plugin generation that created it and must be tracked
/// by the plugin's lifecycle so unload can dispose it.
/// </summary>
public sealed class EventSubscription : IDisposable
{
    private readonly EventBus _bus;
    private int _revoked;
    private IDisposable? _binding;

    internal EventSubscription(
        EventBus bus,
        EventKind kind,
        IEventOwner owner,
        int priority,
        long sequence,
        string? handlerName)
    {
        _bus = bus;
        Kind = kind;
        Owner = owner;
        Priority = priority;
        Sequence = sequence;
        HandlerName = handlerName;
    }

    /// <summary>Event kind this registration listens to.</summary>
    public EventKind Kind { get; }

    /// <summary>The owning plugin generation.</summary>
    public IEventOwner Owner { get; }

    /// <summary>Plugin id of <see cref="Owner"/>.</summary>
    public string PluginId => Owner.PluginId;

    /// <summary>Generation of <see cref="Owner"/>.</summary>
    public long Generation => Owner.Generation;

    /// <summary>Configured handler priority (higher runs first).</summary>
    public int Priority { get; }

    /// <summary>Monotonic subscription sequence assigned by the bus.</summary>
    public long Sequence { get; }

    /// <summary>Optional handler name supplied at subscription time.</summary>
    public string? HandlerName { get; }

    /// <summary>True once the registration has been revoked (explicitly or by unload).</summary>
    public bool IsRevoked => Volatile.Read(ref _revoked) != 0;

    /// <summary>
    /// Revokes this registration and releases its generation-unload binding.
    /// Idempotent and safe to call from any thread.
    /// </summary>
    public void Dispose()
    {
        if (TryRevoke())
        {
            _bus.Remove(this);
            ReleaseBinding();
        }
    }

    internal bool TryRevoke() => Interlocked.Exchange(ref _revoked, 1) == 0;

    /// <summary>
    /// Revokes this registration from the owner's unload callback. Unlike
    /// <see cref="Dispose"/>, this is the path the generation invokes; it also
    /// releases the now-redundant unload binding.
    /// </summary>
    internal void RevokeFromOwner()
    {
        if (TryRevoke())
        {
            _bus.Remove(this);
            ReleaseBinding();
        }
    }

    /// <summary>
    /// Attaches the generation-unload registration handle. If the subscription was
    /// already revoked the handle is disposed immediately so the generation does not
    /// retain a dead callback.
    /// </summary>
    internal void AttachBinding(IDisposable registration)
    {
        ArgumentNullException.ThrowIfNull(registration);
        if (Interlocked.CompareExchange(ref _binding, registration, null) is not null)
        {
            registration.Dispose();
            return;
        }

        if (IsRevoked)
        {
            ReleaseBinding();
        }
    }

    /// <summary>
    /// Releases the generation-unload registration handle without revoking the
    /// subscription. Called when the bus revokes the registration itself.
    /// </summary>
    internal void ReleaseBinding()
    {
        IDisposable? registration = Interlocked.Exchange(ref _binding, null);
        registration?.Dispose();
    }

    public override string ToString() =>
        $"{Kind} subscription {PluginId}#{Generation} priority={Priority} seq={Sequence}" +
        (HandlerName is null ? string.Empty : $" name='{HandlerName}'");
}
