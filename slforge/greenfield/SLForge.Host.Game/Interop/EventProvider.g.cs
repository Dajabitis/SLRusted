// Derived from wire.json; edit the contract, not this file.
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

internal static unsafe class EventProvider
{
    internal static Events Create() => new()
    {
        Bytes = (uint)sizeof(Events),
        Major = 1,
        ItemPickedUp = &GameIngress.ItemPickedUp,
        FirearmAdsChanged = &GameIngress.FirearmAdsChanged,
        PlayerHealed = &GameIngress.PlayerHealed,
        TrySealEmptyRoster = &GameIngress.TrySealEmptyRoster,
        BeforeDamage = null,
        ItemDropped = &GameIngress.ItemDropped,
        GeneratorStarted = &GameIngress.GeneratorStarted,
        GeneratorEngaged = &GameIngress.GeneratorEngaged,
        GeneratorUnlocked = &GameIngress.GeneratorUnlocked,
        GeneratorDoorToggled = &GameIngress.GeneratorDoorToggled,
        GeneratorActivationStopped = &GameIngress.GeneratorActivationStopped,
        DoorInteracted = &GameIngress.DoorInteracted,
        ElevatorUsed = &GameIngress.ElevatorUsed,
        LockerToggled = &GameIngress.LockerToggled,
        RoundStarted = &GameIngress.RoundStarted,
        RoundEnded = &GameIngress.RoundEnded,
        RoundRestarted = &GameIngress.RoundRestarted,
        PlayerAdded = &GameIngress.PlayerAdded,
        PlayerJoined = &GameIngress.PlayerJoined,
        Scp914Activated = &GameIngress.Scp914Activated,
        Scp914KnobChanged = &GameIngress.Scp914KnobChanged,
        Scp914CycleCompleted = &GameIngress.Scp914CycleCompleted,
    };
}
