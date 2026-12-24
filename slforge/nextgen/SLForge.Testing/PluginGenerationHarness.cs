using System;
using System.Collections.Generic;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;

namespace SLForge.Testing;

/// <summary>
/// A thin owner/generation fixture for verifying handler registration and retirement
/// at the NextGen event boundary. Subscriptions are created through the production
/// <see cref="EventBus"/> with the production <see cref="EventOwner"/> rules, and
/// <see cref="Unload"/> mirrors a generation retirement by deactivating the owner and
/// revoking its subscriptions. It does not model managed plugin loading, manifest
/// validation, configuration, commands or the game.
/// </summary>
public sealed class PluginGenerationHarness : IDisposable
{
    private readonly List<EventSubscription> _subscriptions = new();

    /// <summary>Plugin id used when a caller does not supply one.</summary>
    public const string DefaultPluginId = "fixture.plugin";

    /// <summary>Creates an active generation on <paramref name="bus"/> or on a new bus.</summary>
    /// <param name="bus">Existing bus to share with other generations, or <c>null</c> for a fresh one.</param>
    /// <param name="pluginId">Stable plugin identifier.</param>
    /// <param name="generation">Monotonic load generation; production requires a positive value.</param>
    public PluginGenerationHarness(EventBus? bus = null, string pluginId = DefaultPluginId, long generation = 1)
    {
        Bus = bus ?? new EventBus();
        Owner = new EventOwner(pluginId, generation);
    }

    /// <summary>The event bus this generation registers on.</summary>
    public EventBus Bus { get; }

    /// <summary>The production owner representing this plugin generation.</summary>
    public EventOwner Owner { get; }

    /// <summary>True until <see cref="Unload"/> deactivates the owner.</summary>
    public bool IsActive => Owner.IsActive;

    /// <summary>Subscriptions created through this harness, including revoked ones.</summary>
    public int TrackedSubscriptionCount => _subscriptions.Count;

    /// <summary>Tracked subscriptions that have not been revoked.</summary>
    public int LiveSubscriptionCount
    {
        get
        {
            var live = 0;
            foreach (var subscription in _subscriptions)
            {
                if (!subscription.IsRevoked)
                {
                    live++;
                }
            }

            return live;
        }
    }

    /// <summary>Registers a pre-damage handler for this generation.</summary>
    /// <param name="handler">Handler invoked by the production dispatch pipeline.</param>
    /// <param name="priority">Higher priorities run first; ties keep registration order.</param>
    /// <param name="handlerName">Optional diagnostic name.</param>
    public EventSubscription SubscribeBefore(
        SLForge.NextGen.Runtime.Events.EventHandler<BeforeDamageArgs> handler,
        int priority = 0,
        string? handlerName = null)
    {
        ArgumentNullException.ThrowIfNull(handler);
        var subscription = Bus.SubscribeBeforeDamage(Owner, handler, priority, handlerName);
        _subscriptions.Add(subscription);
        return subscription;
    }

    /// <summary>Registers a post-damage handler for this generation.</summary>
    /// <param name="handler">Handler invoked by the production dispatch pipeline.</param>
    /// <param name="priority">Higher priorities run first; ties keep registration order.</param>
    /// <param name="handlerName">Optional diagnostic name.</param>
    public EventSubscription SubscribeAfter(
        SLForge.NextGen.Runtime.Events.EventHandler<AfterDamageArgs> handler,
        int priority = 0,
        string? handlerName = null)
    {
        ArgumentNullException.ThrowIfNull(handler);
        var subscription = Bus.SubscribeAfterDamage(Owner, handler, priority, handlerName);
        _subscriptions.Add(subscription);
        return subscription;
    }

    /// <summary>Dispatches the pre-damage channel on the harness bus.</summary>
    public BeforeDamageDispatch Dispatch(BeforeDamageArgs args)
    {
        ArgumentNullException.ThrowIfNull(args);
        return Bus.BeforeDamage.Dispatch(args);
    }

    /// <summary>Dispatches the post-damage channel on the harness bus.</summary>
    public AfterDamageDispatch Dispatch(AfterDamageArgs args)
    {
        ArgumentNullException.ThrowIfNull(args);
        return Bus.AfterDamage.Dispatch(args);
    }

    /// <summary>
    /// Deactivates this generation, revokes its bus subscriptions and disposes the
    /// handles created through this harness. Idempotent. This is a test-side mirror of
    /// retirement, not a call into the managed plugin host.
    /// </summary>
    /// <returns>Number of subscriptions the bus revoked for this owner.</returns>
    public int Unload()
    {
        if (!Owner.IsActive)
        {
            return 0;
        }

        Owner.Deactivate();
        var revoked = Bus.RevokeOwner(Owner);
        foreach (var subscription in _subscriptions)
        {
            subscription.Dispose();
        }

        return revoked;
    }

    /// <summary>Unloads this generation. Safe to call more than once.</summary>
    public void Dispose() => Unload();
}
