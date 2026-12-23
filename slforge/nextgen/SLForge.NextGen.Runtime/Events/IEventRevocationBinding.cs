using System;

namespace SLForge.NextGen.Runtime.Events;

/// <summary>
/// Optional lifecycle hook implemented by an event owner that can notify the bus
/// when a plugin generation unloads. The bus binds each new subscription to the
/// owner through this interface, so unloading the generation revokes the
/// registration even if the plugin never disposes its <see cref="EventSubscription"/>.
/// </summary>
/// <remarks>
/// <para>
/// <see cref="BindRevocation"/> registers a callback that the owner invokes exactly
/// once when the generation unloads (or otherwise retires). The callback marks the
/// subscription revoked and removes it from the bus. The returned handle unregisters
/// the callback; it does <b>not</b> revoke the subscription, so a plugin that
/// disposes its subscription normally should release both.
/// </para>
/// <para>
/// Drain does not revoke; only unload/retirement does. The owner must not reactivate
/// a generation after it has invoked the callbacks, so a revoked registration can
/// never become live again.
/// </para>
/// </remarks>
public interface IEventRevocationBinding
{
    /// <summary>
    /// Registers <paramref name="revoke"/> to run once when the owner generation
    /// unloads. Returns a handle that unregisters the callback when disposed.
    /// </summary>
    /// <exception cref="InvalidOperationException">
    /// The owner is not in a state that can accept new subscriptions (for example it
    /// has already drained, been disabled or unloaded).
    /// </exception>
    IDisposable BindRevocation(Action revoke);
}
