using System.Reflection;
using LabApi.Events.Arguments.PlayerEvents;
using LabApi.Events.Arguments.Scp049Events;
using LabApi.Events.Arguments.Scp096Events;
using LabApi.Events.Arguments.Scp914Events;
using LabApi.Events.Arguments.ServerEvents;
using LabApi.Events.Arguments.WarheadEvents;
using LabApi.Events.Handlers;
using LabApi.Features.Console;

namespace LabApi.Events.CustomHandlers;

/// <summary>A plugin's class overrides the methods of the events it wants.</summary>
public abstract class CustomEventsHandler
{
    internal List<(IHandlers Event, Delegate Handler)> Registered { get; } = [];


    public virtual void OnPlayerJoined(PlayerJoinedEventArgs ev) { }
    public virtual void OnPlayerLeft(PlayerLeftEventArgs ev) { }
    public virtual void OnPlayerChangedRole(PlayerChangedRoleEventArgs ev) { }
    public virtual void OnPlayerSpawned(PlayerSpawnedEventArgs ev) { }
    public virtual void OnPlayerInteractingDoor(PlayerInteractingDoorEventArgs ev) { }
    public virtual void OnPlayerInteractingLocker(PlayerInteractingLockerEventArgs ev) { }
    public virtual void OnPlayerUnlockingGenerator(PlayerUnlockingGeneratorEventArgs ev) { }
    public virtual void OnPlayerUnlockingWarheadButton(PlayerUnlockingWarheadButtonEventArgs ev) { }
    public virtual void OnPlayerEscaping(PlayerEscapingEventArgs ev) { }
    public virtual void OnPlayerEscaped(PlayerEscapedEventArgs ev) { }
    public virtual void OnPlayerHurting(PlayerHurtingEventArgs ev) { }
    public virtual void OnPlayerHurt(PlayerHurtEventArgs ev) { }
    public virtual void OnPlayerUpdatingEffect(PlayerEffectUpdatingEventArgs ev) { }
    public virtual void OnPlayerFlippingCoin(PlayerFlippingCoinEventArgs ev) { }
    public virtual void OnPlayerPickingUpItem(PlayerPickingUpItemEventArgs ev) { }
    public virtual void OnPlayerChangingItem(PlayerChangingItemEventArgs ev) { }
    public virtual void OnPlayerChangedItem(PlayerChangedItemEventArgs ev) { }
    public virtual void OnPlayerUsingItem(PlayerUsingItemEventArgs ev) { }
    public virtual void OnPlayerUsedItem(PlayerUsedItemEventArgs ev) { }
    public virtual void OnPlayerDying(PlayerDyingEventArgs ev) { }
    public virtual void OnPlayerDeath(PlayerDeathEventArgs ev) { }
    public virtual void OnPlayerChangingRole(PlayerChangingRoleEventArgs ev) { }
    public virtual void OnPlayerUpdatedEffect(PlayerEffectUpdatedEventArgs ev) { }
    public virtual void OnPlayerCuffing(PlayerCuffingEventArgs ev) { }
    public virtual void OnPlayerCuffed(PlayerCuffedEventArgs ev) { }
    public virtual void OnPlayerUncuffing(PlayerUncuffingEventArgs ev) { }
    public virtual void OnPlayerUncuffed(PlayerUncuffedEventArgs ev) { }
    public virtual void OnPlayerDroppingItem(PlayerDroppingItemEventArgs ev) { }
    public virtual void OnPlayerDroppedItem(PlayerDroppedItemEventArgs ev) { }
    public virtual void OnPlayerPickedUpItem(PlayerPickedUpItemEventArgs ev) { }
    public virtual void OnPlayerThrowingProjectile(PlayerThrowingProjectileEventArgs ev) { }
    public virtual void OnPlayerThrewProjectile(PlayerThrewProjectileEventArgs ev) { }
    public virtual void OnPlayerShootingWeapon(PlayerShootingWeaponEventArgs ev) { }
    public virtual void OnPlayerShotWeapon(PlayerShotWeaponEventArgs ev) { }
    public virtual void OnPlayerDryFiredWeapon(PlayerDryFiredWeaponEventArgs ev) { }
    public virtual void OnPlayerReloadingWeapon(PlayerReloadingWeaponEventArgs ev) { }
    public virtual void OnPlayerReloadedWeapon(PlayerReloadedWeaponEventArgs ev) { }
    public virtual void OnPlayerUnloadingWeapon(PlayerUnloadingWeaponEventArgs ev) { }
    public virtual void OnPlayerUnloadedWeapon(PlayerUnloadedWeaponEventArgs ev) { }
    public virtual void OnPlayerCancelledUsingItem(PlayerCancelledUsingItemEventArgs ev) { }
    public virtual void OnPlayerToggledRadio(PlayerToggledRadioEventArgs ev) { }
    public virtual void OnPlayerEnteringPocketDimension(PlayerEnteringPocketDimensionEventArgs ev) { }
    public virtual void OnPlayerEnteredPocketDimension(PlayerEnteredPocketDimensionEventArgs ev) { }
    public virtual void OnPlayerLeftPocketDimension(PlayerLeftPocketDimensionEventArgs ev) { }
    public virtual void OnPlayerTriggeringTesla(PlayerTriggeringTeslaEventArgs ev) { }
    public virtual void OnPlayerTriggeredTesla(PlayerTriggeredTeslaEventArgs ev) { }
    public virtual void OnPlayerInteractingScp330(PlayerInteractingScp330EventArgs ev) { }
    public virtual void OnPlayerInteractedDoor(PlayerInteractedDoorEventArgs ev) { }
    public virtual void OnPlayerInteractedElevator(PlayerInteractedElevatorEventArgs ev) { }
    public virtual void OnPlayerInteractedLocker(PlayerInteractedLockerEventArgs ev) { }
    public virtual void OnPlayerOpenedGenerator(PlayerOpenedGeneratorEventArgs ev) { }
    public virtual void OnPlayerClosedGenerator(PlayerClosedGeneratorEventArgs ev) { }
    public virtual void OnPlayerActivatedGenerator(PlayerActivatedGeneratorEventArgs ev) { }
    public virtual void OnPlayerDeactivatedGenerator(PlayerDeactivatedGeneratorEventArgs ev) { }
    public virtual void OnPlayerUnlockedGenerator(PlayerUnlockedGeneratorEventArgs ev) { }
    public virtual void OnPlayerUnlockedWarheadButton(PlayerUnlockedWarheadButtonEventArgs ev) { }
    public virtual void OnPlayerInteractedWarheadLever(PlayerInteractedWarheadLeverEventArgs ev) { }
    public virtual void OnPlayerChangedSpectator(PlayerChangedSpectatorEventArgs ev) { }
    public virtual void OnPlayerRoomChanged(PlayerRoomChangedEventArgs ev) { }
    public virtual void OnPlayerZoneChanged(PlayerZoneChangedEventArgs ev) { }

    public virtual void OnServerWaitingForPlayers() { }
    public virtual void OnServerRoundStarted() { }
    public virtual void OnServerRoundRestarted() { }
    public virtual void OnServerRoundEnded(RoundEndedEventArgs ev) { }
    public virtual void OnServerWaveRespawned(WaveRespawnedEventArgs ev) { }
    public virtual void OnServerProjectileExploding(ProjectileExplodingEventArgs ev) { }
    public virtual void OnServerRoundEnding(RoundEndingEventArgs ev) { }
    public virtual void OnServerWaveRespawning(WaveRespawningEventArgs ev) { }
    public virtual void OnServerProjectileExploded(ProjectileExplodedEventArgs ev) { }
    public virtual void OnServerLczDecontaminationAnnounced(LczDecontaminationAnnouncedEventArgs ev) { }
    public virtual void OnServerGeneratorActivated(GeneratorActivatedEventArgs ev) { }

    public virtual void OnWarheadDetonated(WarheadDetonatedEventArgs ev) { }
    public virtual void OnWarheadStarting(WarheadStartingEventArgs ev) { }
    public virtual void OnWarheadStarted(WarheadStartedEventArgs ev) { }
    public virtual void OnWarheadStopping(WarheadStoppingEventArgs ev) { }
    public virtual void OnWarheadStopped(WarheadStoppedEventArgs ev) { }

    public virtual void OnScp049ResurrectedBody(Scp049ResurrectedBodyEventArgs ev) { }

    public virtual void OnScp096AddingTarget(Scp096AddingTargetEventArgs ev) { }

    public virtual void OnScp914Activated(Scp914ActivatedEventArgs ev) { }
    public virtual void OnScp914KnobChanged(Scp914KnobChangedEventArgs ev) { }
}

public static class CustomHandlersManager
{
    public static void RegisterEventsHandler<T>(T handler) where T : CustomEventsHandler
    {
        Dictionary<string, FieldInfo> events = AllEvents.Groups
            .SelectMany(group => group.GetFields(BindingFlags.Public | BindingFlags.Static))
            .ToDictionary(field => $"On{field.DeclaringType!.Name[..^"Events".Length]}{field.Name}");
        foreach (MethodInfo method in handler.GetType().GetMethods(BindingFlags.Public | BindingFlags.Instance))
        {
            Type? origin = method.GetBaseDefinition().DeclaringType;
            if (origin == typeof(CustomEventsHandler) && method.DeclaringType != origin)
            {
                FieldInfo field = events[method.Name];
                Type type = field.FieldType.IsGenericType
                    ? typeof(LabEventHandler<>).MakeGenericType(field.FieldType.GetGenericArguments())
                    : typeof(LabEventHandler);
                (IHandlers Event, Delegate Handler) entry = ((IHandlers)field.GetValue(null)!, method.CreateDelegate(type, handler));
                entry.Event.Add(entry.Handler);
                handler.Registered.Add(entry);
            }
            // It overrides a method that LabAPI has and the bridge lacks: the runtime takes it for a new one.
            else if (origin != typeof(CustomEventsHandler) && method is { IsVirtual: true, IsFinal: false } && IsHandler(method))
                Logger.Write("LabAPI", "WARN", $"{handler.GetType().Assembly.GetName().Name} waits for an event the bridge does not have yet: {method.Name}");
        }
    }

    private static bool IsHandler(MethodInfo method)
    {
        if (!Groups.Any(group => method.Name.StartsWith(group, StringComparison.Ordinal)))
            return false;
        try
        {
            ParameterInfo[] parameters = method.GetParameters();
            return method.ReturnType == typeof(void) && parameters.Length < 2 && parameters.All(parameter =>
                parameter.ParameterType.Namespace?.StartsWith("LabApi.Events.Arguments", StringComparison.Ordinal) == true);
        }
        // The bridge lacks the class of its argument as well.
        catch (Exception e) when (e is TypeLoadException or FileNotFoundException)
        {
            return true;
        }
    }

    private static readonly string[] Groups = ["OnPlayer", "OnServer", "OnWarhead", "OnScp", "OnObjective"];

    public static void UnregisterEventsHandler<T>(T handler) where T : CustomEventsHandler
    {
        foreach ((IHandlers labEvent, Delegate method) in handler.Registered)
            labEvent.Remove(method);
        handler.Registered.Clear();
    }
}
