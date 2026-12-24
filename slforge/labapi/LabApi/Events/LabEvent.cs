using System.Reflection;
using LabApi.Events.Arguments.Interfaces;
using LabApi.Features.Console;
using LabApi.Loader.Features.Plugins.Enums;

namespace LabApi.Events
{
    public delegate void LabEventHandler();

    public delegate void LabEventHandler<in TEventArgs>(TEventArgs ev) where TEventArgs : EventArgs;

    /// <summary>Handlers by priority, then in the order they were added. One that throws does not stop the others.</summary>
    internal sealed class HandlerList<T> where T : Delegate
    {
        private readonly List<(LoadPriority Priority, T Handler)> _handlers = [];

        public void Add(T handler)
        {
            LoadPriority priority = handler.Method.GetCustomAttribute<Attributes.EventPriorityAttribute>()?.Priority ?? LoadPriority.Medium;
            int at = _handlers.FindIndex(known => known.Priority > priority);
            _handlers.Insert(at < 0 ? _handlers.Count : at, (priority, handler));
        }

        public void Remove(T handler)
        {
            int at = _handlers.FindIndex(known => known.Handler == handler);
            if (at >= 0)
                _handlers.RemoveAt(at);
        }

        public bool IsEmpty => _handlers.Count == 0;
        public void Clear() => _handlers.Clear();

        public void Invoke(Action<T> call)
        {
            foreach ((_, T handler) in _handlers.ToArray())
            {
                string plugin = handler.Method.DeclaringType?.Assembly.GetName().Name ?? "LabAPI";
                string? outer = Logger.Running;
                Logger.Running = plugin;
                try { call(handler); }
                catch (Exception e) { Logger.Write(plugin, "ERROR", $"Event handler {handler.Method.Name} failed: {e}"); }
                finally { Logger.Running = outer; }
            }
        }
    }

    public class LabEvent
    {
        private readonly HandlerList<LabEventHandler> _handlers = new();

        public static LabEvent operator +(LabEvent labEvent, LabEventHandler handler)
        {
            labEvent._handlers.Add(handler);
            return labEvent;
        }

        public static LabEvent operator -(LabEvent labEvent, LabEventHandler handler)
        {
            labEvent._handlers.Remove(handler);
            return labEvent;
        }

        internal void Clear() => _handlers.Clear();
        internal void Invoke() => _handlers.Invoke(handler => handler());
    }

    public class LabEvent<TEventArgs> where TEventArgs : EventArgs
    {
        private readonly HandlerList<LabEventHandler<TEventArgs>> _handlers = new();

        public static LabEvent<TEventArgs> operator +(LabEvent<TEventArgs> labEvent, LabEventHandler<TEventArgs> handler)
        {
            labEvent._handlers.Add(handler);
            return labEvent;
        }

        public static LabEvent<TEventArgs> operator -(LabEvent<TEventArgs> labEvent, LabEventHandler<TEventArgs> handler)
        {
            labEvent._handlers.Remove(handler);
            return labEvent;
        }

        internal bool IsUsed => !_handlers.IsEmpty;
        internal void Clear() => _handlers.Clear();
        internal void Invoke(TEventArgs args) => _handlers.Invoke(handler => handler(args));
    }
}

namespace LabApi.Events.Attributes
{
    [AttributeUsage(AttributeTargets.Method)]
    public class EventPriorityAttribute(LoadPriority priority) : Attribute
    {
        public LoadPriority Priority { get; } = priority;
    }
}

namespace LabApi.Events.Handlers
{
    using Arguments.PlayerEvents;
    using Arguments.Scp096Events;
    using Arguments.ServerEvents;
    using Arguments.WarheadEvents;

    // Only events the server raises are here, so that a plugin that needs another one says so when it loads.
    public static class PlayerEvents
    {
        public static LabEvent<PlayerJoinedEventArgs> Joined = new();
        public static LabEvent<PlayerLeftEventArgs> Left = new();
        public static LabEvent<PlayerChangedRoleEventArgs> ChangedRole = new();
        public static LabEvent<PlayerSpawnedEventArgs> Spawned = new();
        public static LabEvent<PlayerInteractingDoorEventArgs> InteractingDoor = new();
        public static LabEvent<PlayerInteractingLockerEventArgs> InteractingLocker = new();
        public static LabEvent<PlayerUnlockingGeneratorEventArgs> UnlockingGenerator = new();
        public static LabEvent<PlayerUnlockingWarheadButtonEventArgs> UnlockingWarheadButton = new();
        public static LabEvent<PlayerEscapingEventArgs> Escaping = new();
        public static LabEvent<PlayerEscapedEventArgs> Escaped = new();
        public static LabEvent<PlayerHurtingEventArgs> Hurting = new();
        public static LabEvent<PlayerHurtEventArgs> Hurt = new();
        public static LabEvent<PlayerEffectUpdatingEventArgs> UpdatingEffect = new();
        public static LabEvent<PlayerFlippingCoinEventArgs> FlippingCoin = new();
        public static LabEvent<PlayerPickingUpItemEventArgs> PickingUpItem = new();
        public static LabEvent<PlayerChangingItemEventArgs> ChangingItem = new();
        public static LabEvent<PlayerChangedItemEventArgs> ChangedItem = new();
        public static LabEvent<PlayerUsingItemEventArgs> UsingItem = new();
        public static LabEvent<PlayerUsedItemEventArgs> UsedItem = new();
        public static LabEvent<PlayerDyingEventArgs> Dying = new();
        public static LabEvent<PlayerDeathEventArgs> Death = new();

        internal static void Clear()
        {
            Joined.Clear();
            Left.Clear();
            ChangedRole.Clear();
            Spawned.Clear();
            InteractingDoor.Clear();
            InteractingLocker.Clear();
            UnlockingGenerator.Clear();
            UnlockingWarheadButton.Clear();
            Escaping.Clear();
            Escaped.Clear();
            Hurting.Clear();
            Hurt.Clear();
            UpdatingEffect.Clear();
            FlippingCoin.Clear();
            PickingUpItem.Clear();
            ChangingItem.Clear();
            ChangedItem.Clear();
            UsingItem.Clear();
            UsedItem.Clear();
            Dying.Clear();
            Death.Clear();
        }
    }

    public static class ServerEvents
    {
        public static LabEvent WaitingForPlayers = new();
        public static LabEvent RoundStarted = new();
        public static LabEvent RoundRestarted = new();
        public static LabEvent<RoundEndedEventArgs> RoundEnded = new();
        public static LabEvent<WaveRespawnedEventArgs> WaveRespawned = new();
        public static LabEvent<ProjectileExplodingEventArgs> ProjectileExploding = new();

        internal static void Clear()
        {
            WaitingForPlayers.Clear();
            RoundStarted.Clear();
            RoundRestarted.Clear();
            RoundEnded.Clear();
            WaveRespawned.Clear();
            ProjectileExploding.Clear();
        }
    }

    public static class Scp096Events
    {
        public static LabEvent<Scp096AddingTargetEventArgs> AddingTarget = new();

        internal static void Clear() => AddingTarget.Clear();
    }

    public static class WarheadEvents
    {
        public static LabEvent<WarheadDetonatedEventArgs> Detonated = new();

        internal static void Clear() => Detonated.Clear();
    }
}
