namespace SLForge.SDK.Events;

/// <summary>A live player, resolved at delivery on the server owner thread.</summary>
public readonly record struct PlayerJoinedEvent(Player Player);

/// <summary>Subscriptions belong to this plugin generation. Dispose the returned token to unsubscribe early.</summary>
public sealed class PlayerSubscriptions
{
    readonly IPluginEvents events;
    readonly Action<Action> defer;

    internal PlayerSubscriptions(IPluginEvents events, Action<Action> defer) =>
        (this.events, this.defer) = (events, defer);

    /// <summary>Runs at the next safe owner-command phase, not inside the native join.
    /// The callback is skipped on missing identity, disconnect, role/incarnation change, or if the
    /// subscription was disposed before delivery. Queue failures are logged by the host.</summary>
    public IDisposable Joined(Action<PlayerJoinedEvent> handler, int priority = 0)
    {
        ArgumentNullException.ThrowIfNull(handler);
        return new JoinSubscription(events, defer, handler, priority);
    }

    /// <summary>Synchronous staged decision. Read the captured player snapshot and
    /// edit Damage or IsAllowed; live world calls are not available in this callback.</summary>
    public IDisposable Hurting(Action<BeforeDamageEvent> handler, int priority = 0) =>
        events.BeforeDamage(handler, priority);

    sealed class JoinSubscription : IDisposable
    {
        readonly IDisposable registration;
        readonly Action<Action> defer;
        Action<PlayerJoinedEvent>? handler;

        internal JoinSubscription(IPluginEvents events, Action<Action> defer,
            Action<PlayerJoinedEvent> handler, int priority)
        {
            this.defer = defer;
            this.handler = handler;
            registration = events.PlayerJoined(OnJoined, priority);
        }

        void OnJoined(PlayerEvent joined)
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
