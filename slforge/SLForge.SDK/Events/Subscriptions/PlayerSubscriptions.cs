namespace SLForge.SDK.Events;

/// <summary>A live player, resolved at delivery on the server owner thread.</summary>
public readonly record struct PlayerJoinedEvent(Player Player);

/// <summary>Subscriptions belong to this plugin generation. Dispose the returned token to unsubscribe early.</summary>
public sealed partial class PlayerSubscriptions
{
    private readonly PluginEventSubscriptions events;
    private readonly Action<Action> defer;

    internal PlayerSubscriptions(PluginEventSubscriptions events, Action<Action> defer) =>
        (this.events, this.defer) = (events, defer);

    /// <summary>Runs at the next safe owner-command phase, not inside the native join.
    /// The callback is skipped on missing identity, disconnect, role/incarnation change, or if the
    /// subscription was disposed before delivery. Queue failures are logged by the host.</summary>
    public IDisposable Joined(Action<PlayerJoinedEvent> handler, int priority = 0)
    {
        ArgumentNullException.ThrowIfNull(handler);
        return new JoinSubscription(events, defer, handler, priority);
    }

    /// <summary>
    /// Subscribes to completed role assignments. Higher priority runs first; ties keep
    /// registration order. The returned token unsubscribes. All subscriptions die with
    /// the plugin instance on unload/reload.
    /// </summary>
    public IDisposable RoleChanged(Action<RoleChangedEvent> handler, int priority = 0) =>
        events.RoleChangedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to players being added (before authentication). Same lifetime/priority rules as <see cref="RoleChanged"/>.</summary>
    public IDisposable Added(Action<PlayerEvent> handler, int priority = 0) =>
        events.playerAdded.Subscribe(handler, priority);

    /// <summary>Subscribes to players becoming ready (joined). Same rules as <see cref="PlayerAdded"/>.</summary>
    public IDisposable JoinedSnapshot(Action<PlayerEvent> handler, int priority = 0) =>
        events.playerJoined.Subscribe(handler, priority);

    /// <summary>Subscribes to players about to be removed. Same rules as <see cref="PlayerAdded"/>.</summary>
    public IDisposable Leaving(Action<PlayerEvent> handler, int priority = 0) =>
        events.playerLeaving.Subscribe(handler, priority);

    /// <summary>
    /// Subscribes before damage commits, with staged mutation rules: handlers of one
    /// plugin share one args instance in priority order; invalid or throwing handlers
    /// discard their own changes. Accepted cancellation remains sticky.
    /// </summary>
    public IDisposable Hurting(Action<BeforeDamageEvent> handler, int priority = 0) =>
        events.damageHandlers.Subscribe(handler, priority);

    /// <summary>Subscribes before a role assignment commits. Same staged rules as <see cref="BeforeDamage"/>.</summary>
    public IDisposable ChangingRole(Action<BeforeRoleChangeEvent> handler, int priority = 0) =>
        events.roleChangeHandlers.Subscribe(handler, priority);

    /// <summary>Subscribes after a player dies through the damage pipeline. Informational only.</summary>
    public IDisposable Died(Action<PlayerDiedEvent> handler, int priority = 0) =>
        events.PlayerDiedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes after health increases through the central add-health path. Informational only.</summary>
    public IDisposable Healed(Action<PlayerHealedEvent> handler, int priority = 0) =>
        events.PlayerHealedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to PlayerEscaped events. Informational only.</summary>
    public IDisposable Escaped(Action<PlayerEscapedEvent> handler, int priority = 0) =>
        events.PlayerEscapedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to PlayerTeleported events. Informational only.</summary>
    public IDisposable Teleported(Action<PlayerTeleportedEvent> handler, int priority = 0) =>
        events.PlayerTeleportedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to PlayerHandcuffed events. Informational only.</summary>
    public IDisposable Handcuffed(Action<PlayerHandcuffedEvent> handler, int priority = 0) =>
        events.PlayerHandcuffedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to PlayerHandcuffsRemoved events. Informational only.</summary>
    public IDisposable HandcuffsRemoved(Action<PlayerHandcuffsRemovedEvent> handler, int priority = 0) =>
        events.PlayerHandcuffsRemovedChannel.Subscribe(handler, priority);

    /// <summary>Subscribes to SpectatingTargetChanged events. Informational only.</summary>
    public IDisposable SpectatingTargetChanged(Action<SpectatingTargetChangedEvent> handler, int priority = 0) =>
        events.SpectatingTargetChangedChannel.Subscribe(handler, priority);

    private sealed class JoinSubscription : IDisposable
    {
        private readonly IDisposable registration;
        private readonly Action<Action> defer;
        private Action<PlayerJoinedEvent>? handler;

        internal JoinSubscription(PluginEventSubscriptions events, Action<Action> defer,
            Action<PlayerJoinedEvent> handler, int priority)
        {
            this.defer = defer;
            this.handler = handler;
            registration = events.playerJoined.Subscribe(OnJoined, priority);
        }

        private void OnJoined(PlayerEvent joined)
        {
            var identity = joined.IncarnationIdentity;
            if (!identity.IsComplete) return;
            defer(() =>
            {
                var current = Volatile.Read(ref handler);
                if (current is not null && identity.TryResolve(out var player))
                    current(new(player));
            });
        }

        public void Dispose()
        {
            if (Interlocked.Exchange(ref handler, null) is not null)
                registration.Dispose();
        }
    }
}
