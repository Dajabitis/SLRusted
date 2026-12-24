using System;
using System.Collections.Generic;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;

namespace SLForge.NextGen.Runtime.Hosting;

/// <summary>
/// Supported plugin-facing registration surface for the active NextGen host.
/// A plugin obtains the host's implementation through
/// <c>Context.Services.Get&lt;INextGenPluginRegistration&gt;()</c>; it never
/// needs to discover the live <see cref="ProposalOnlyBeforeDamageBridge"/>,
/// <see cref="NextGenAfterDamageDispatcher"/> or host instance by reflection.
/// </summary>
/// <remarks>
/// The service is published by the Greenfield host only when NextGen activation
/// succeeded. A plugin that asks for it while NextGen is OFF fails closed
/// (the service is absent). While enabled, calls are bound to the plugin's live
/// host generation: each registration is revoked and its inventory row removed
/// when the plugin is disabled, unloaded or reloaded.
/// </remarks>
public interface INextGenPluginRegistration
{
    /// <summary>True when the host published the NextGen BeforeDamage route.</summary>
    bool BeforeDamageAvailable { get; }

    /// <summary>True when the host published the additive native AfterDamage route.</summary>
    bool AfterDamageAvailable { get; }

    /// <summary>
    /// Registers a NextGen BeforeDamage handler and returns its registration handle.
    /// Disposing the handle removes the handler before unload; the host also
    /// disposes it automatically when the plugin generation retires.
    /// </summary>
    /// <exception cref="InvalidOperationException">The BeforeDamage route is not active.</exception>
    IDisposable RegisterBeforeDamage(SLForge.NextGen.Runtime.Events.EventHandler<BeforeDamageArgs> handler, int priority = 0, string? handlerName = null);

    /// <summary>
    /// Registers a NextGen AfterDamage handler and returns its registration handle.
    /// The handler observes the native post-commit values and cannot alter them.
    /// Disposing the handle removes the handler before unload; the host also
    /// disposes it automatically when the plugin generation retires.
    /// </summary>
    /// <exception cref="InvalidOperationException">The AfterDamage route is not active.</exception>
    IDisposable RegisterAfterDamage(SLForge.NextGen.Runtime.Events.EventHandler<AfterDamageArgs> handler, int priority = 0, string? handlerName = null);
}

/// <summary>
/// One plugin generation's registration set over an active host's NextGen routes.
/// The owning host session publishes an instance through its plugin
/// <c>IServiceAccess</c>; the owner identity is the same plugin id and generation
/// the host loader assigned to the plugin.
/// </summary>
public sealed class NextGenPluginRegistration : INextGenPluginRegistration, IDisposable
{
    private readonly ProposalOnlyBeforeDamageBridge? beforeDamage;
    private readonly NextGenAfterDamageDispatcher? afterDamage;
    private readonly EventOwner owner;
    private readonly object gate = new();
    private readonly List<IDisposable> registrations = new();
    private bool disposed;

    /// <summary>
    /// Creates a registration surface for one plugin generation. At least one route
    /// must be active; the host passes both when the private AfterDamage route is
    /// enabled.
    /// </summary>
    public NextGenPluginRegistration(
        string pluginId,
        long generation,
        ProposalOnlyBeforeDamageBridge? beforeDamage,
        NextGenAfterDamageDispatcher? afterDamage)
    {
        if (beforeDamage is null && afterDamage is null)
            throw new ArgumentException("At least one active NextGen route is required.", nameof(beforeDamage));
        if (beforeDamage is not null && afterDamage is not null && !ReferenceEquals(beforeDamage.Bus, afterDamage.Bus))
            throw new ArgumentException("BeforeDamage and AfterDamage must use the same NextGen EventBus.", nameof(afterDamage));

        owner = new EventOwner(pluginId, generation);
        this.beforeDamage = beforeDamage;
        this.afterDamage = afterDamage;
    }

    /// <inheritdoc />
    public bool BeforeDamageAvailable => beforeDamage is not null;

    /// <inheritdoc />
    public bool AfterDamageAvailable => afterDamage is not null;

    /// <inheritdoc />
    public IDisposable RegisterBeforeDamage(SLForge.NextGen.Runtime.Events.EventHandler<BeforeDamageArgs> handler, int priority = 0, string? handlerName = null)
    {
        ArgumentNullException.ThrowIfNull(handler);
        ProposalOnlyBeforeDamageBridge bridge = beforeDamage
            ?? throw new InvalidOperationException(
                "NextGen BeforeDamage registration is unavailable: the host did not activate SLFORGE_NEXTGEN_BEFORE_DAMAGE.");
        lock (gate)
        {
            ThrowIfDisposed();
            IDisposable registration = bridge.RegisterTracked(owner, handler, priority, handlerName, "plugin");
            registrations.Add(registration);
            return registration;
        }
    }

    /// <inheritdoc />
    public IDisposable RegisterAfterDamage(SLForge.NextGen.Runtime.Events.EventHandler<AfterDamageArgs> handler, int priority = 0, string? handlerName = null)
    {
        ArgumentNullException.ThrowIfNull(handler);
        NextGenAfterDamageDispatcher dispatcher = afterDamage
            ?? throw new InvalidOperationException(
                "NextGen AfterDamage registration is unavailable: the host did not create the post-commit dispatcher " +
                "(it requires NextGen pre activation and SLFORGE_PRIVATE_AFTER_DAMAGE=1).");
        string name = string.IsNullOrWhiteSpace(handlerName) ? handler.Method.Name : handlerName!;
        lock (gate)
        {
            ThrowIfDisposed();
            IDisposable registration = dispatcher.Bus.SubscribeAfterDamage(owner, handler, priority, name);
            registrations.Add(registration);
            return registration;
        }
    }

    /// <summary>
    /// Revokes every handler registered by this plugin generation and marks the
    /// owner inactive. Idempotent; the host calls this during plugin cleanup.
    /// </summary>
    public void Dispose()
    {
        IDisposable[] remaining;
        lock (gate)
        {
            if (disposed) return;
            disposed = true;
            remaining = registrations.ToArray();
            registrations.Clear();
        }

        owner.Deactivate();
        for (int i = remaining.Length - 1; i >= 0; i--) remaining[i].Dispose();
    }

    private void ThrowIfDisposed()
    {
        if (disposed)
            throw new ObjectDisposedException(nameof(NextGenPluginRegistration),
                "The plugin generation has retired; NextGen registration is closed.");
    }
}
