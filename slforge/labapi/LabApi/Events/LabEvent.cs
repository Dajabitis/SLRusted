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

    internal interface IHandlers
    {
        void Clear();
        void Add(Delegate handler);
        void Remove(Delegate handler);
    }

    public class LabEvent : IHandlers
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

        void IHandlers.Clear() => _handlers.Clear();
        void IHandlers.Add(Delegate handler) => _handlers.Add((LabEventHandler)handler);
        void IHandlers.Remove(Delegate handler) => _handlers.Remove((LabEventHandler)handler);
        internal void Invoke() => _handlers.Invoke(handler => handler());
    }

    public class LabEvent<TEventArgs> : IHandlers where TEventArgs : EventArgs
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
        void IHandlers.Clear() => _handlers.Clear();
        void IHandlers.Add(Delegate handler) => _handlers.Add((LabEventHandler<TEventArgs>)handler);
        void IHandlers.Remove(Delegate handler) => _handlers.Remove((LabEventHandler<TEventArgs>)handler);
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
    using Arguments.Scp049Events;
    using Arguments.Scp096Events;
    using Arguments.Scp914Events;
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
        public static LabEvent<PlayerChangingRoleEventArgs> ChangingRole = new();
        public static LabEvent<PlayerEffectUpdatedEventArgs> UpdatedEffect = new();
        public static LabEvent<PlayerCuffingEventArgs> Cuffing = new();
        public static LabEvent<PlayerCuffedEventArgs> Cuffed = new();
        public static LabEvent<PlayerUncuffingEventArgs> Uncuffing = new();
        public static LabEvent<PlayerUncuffedEventArgs> Uncuffed = new();
        public static LabEvent<PlayerDroppingItemEventArgs> DroppingItem = new();
        public static LabEvent<PlayerDroppedItemEventArgs> DroppedItem = new();
        public static LabEvent<PlayerPickedUpItemEventArgs> PickedUpItem = new();
        public static LabEvent<PlayerThrowingProjectileEventArgs> ThrowingProjectile = new();
        public static LabEvent<PlayerThrewProjectileEventArgs> ThrewProjectile = new();
        public static LabEvent<PlayerShootingWeaponEventArgs> ShootingWeapon = new();
        public static LabEvent<PlayerShotWeaponEventArgs> ShotWeapon = new();
        public static LabEvent<PlayerDryFiredWeaponEventArgs> DryFiredWeapon = new();
        public static LabEvent<PlayerReloadingWeaponEventArgs> ReloadingWeapon = new();
        public static LabEvent<PlayerReloadedWeaponEventArgs> ReloadedWeapon = new();
        public static LabEvent<PlayerUnloadingWeaponEventArgs> UnloadingWeapon = new();
        public static LabEvent<PlayerUnloadedWeaponEventArgs> UnloadedWeapon = new();
        public static LabEvent<PlayerCancelledUsingItemEventArgs> CancelledUsingItem = new();
        public static LabEvent<PlayerToggledRadioEventArgs> ToggledRadio = new();
        public static LabEvent<PlayerEnteringPocketDimensionEventArgs> EnteringPocketDimension = new();
        public static LabEvent<PlayerEnteredPocketDimensionEventArgs> EnteredPocketDimension = new();
        public static LabEvent<PlayerLeftPocketDimensionEventArgs> LeftPocketDimension = new();
        public static LabEvent<PlayerTriggeringTeslaEventArgs> TriggeringTesla = new();
        public static LabEvent<PlayerTriggeredTeslaEventArgs> TriggeredTesla = new();
        public static LabEvent<PlayerInteractingScp330EventArgs> InteractingScp330 = new();
        public static LabEvent<PlayerInteractedDoorEventArgs> InteractedDoor = new();
        public static LabEvent<PlayerInteractedElevatorEventArgs> InteractedElevator = new();
        public static LabEvent<PlayerInteractedLockerEventArgs> InteractedLocker = new();
        public static LabEvent<PlayerOpenedGeneratorEventArgs> OpenedGenerator = new();
        public static LabEvent<PlayerClosedGeneratorEventArgs> ClosedGenerator = new();
        public static LabEvent<PlayerActivatedGeneratorEventArgs> ActivatedGenerator = new();
        public static LabEvent<PlayerDeactivatedGeneratorEventArgs> DeactivatedGenerator = new();
        public static LabEvent<PlayerUnlockedGeneratorEventArgs> UnlockedGenerator = new();
        public static LabEvent<PlayerUnlockedWarheadButtonEventArgs> UnlockedWarheadButton = new();
        public static LabEvent<PlayerInteractedWarheadLeverEventArgs> InteractedWarheadLever = new();
        public static LabEvent<PlayerChangedSpectatorEventArgs> ChangedSpectator = new();
        public static LabEvent<PlayerRoomChangedEventArgs> RoomChanged = new();
        public static LabEvent<PlayerZoneChangedEventArgs> ZoneChanged = new();
    }

    public static class ServerEvents
    {
        public static LabEvent WaitingForPlayers = new();
        public static LabEvent RoundStarted = new();
        public static LabEvent RoundRestarted = new();
        public static LabEvent<RoundEndedEventArgs> RoundEnded = new();
        public static LabEvent<WaveRespawnedEventArgs> WaveRespawned = new();
        public static LabEvent<ProjectileExplodingEventArgs> ProjectileExploding = new();
        public static LabEvent<RoundEndingEventArgs> RoundEnding = new();
        public static LabEvent<WaveRespawningEventArgs> WaveRespawning = new();
        public static LabEvent<ProjectileExplodedEventArgs> ProjectileExploded = new();
        public static LabEvent<LczDecontaminationAnnouncedEventArgs> LczDecontaminationAnnounced = new();
        public static LabEvent<GeneratorActivatedEventArgs> GeneratorActivated = new();
    }

    public static class Scp096Events
    {
        public static LabEvent<Scp096AddingTargetEventArgs> AddingTarget = new();
    }

    public static class Scp914Events
    {
        public static LabEvent<Scp914ActivatedEventArgs> Activated = new();
        public static LabEvent<Scp914KnobChangedEventArgs> KnobChanged = new();
    }

    public static class Scp049Events
    {
        public static LabEvent<Scp049ResurrectedBodyEventArgs> ResurrectedBody = new();
    }

    public static class WarheadEvents
    {
        public static LabEvent<WarheadDetonatedEventArgs> Detonated = new();
        public static LabEvent<WarheadStartingEventArgs> Starting = new();
        public static LabEvent<WarheadStartedEventArgs> Started = new();
        public static LabEvent<WarheadStoppingEventArgs> Stopping = new();
        public static LabEvent<WarheadStoppedEventArgs> Stopped = new();
    }

    internal static class AllEvents
    {
        public static readonly Type[] Groups =
        [
            typeof(PlayerEvents), typeof(ServerEvents), typeof(WarheadEvents), typeof(Scp049Events), typeof(Scp096Events), typeof(Scp914Events),
        ];

        /// <summary>Forgets every handler.</summary>
        public static void Clear()
        {
            foreach (FieldInfo field in Groups.SelectMany(group => group.GetFields(BindingFlags.Public | BindingFlags.Static)))
                ((IHandlers)field.GetValue(null)!).Clear();
        }
    }
}
