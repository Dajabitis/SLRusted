using System.Diagnostics;
using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Plugin;
using SLForge.SDK.Native;
using SLForge.Greenfield.Wire;

namespace SLForge.Host.Game;

public sealed partial class GameNotifications
{
    internal void GeneratorStarted(PlayerIncarnationIdentity player, uint generatorNetId)
    {
        Deliver((player, generatorNetId),
            static s => new GeneratorStartedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.generatorNetId, 1),
            static plugin => plugin.HasGeneratorStartedSubscribers,
            static (plugin, value) => plugin.DispatchGeneratorStartedTyped(value),
            "generator_started");
    }

    internal void GeneratorEngaged(PlayerIncarnationIdentity? player, uint generatorNetId)
    {
        Deliver((player, generatorNetId),
            static s => new GeneratorEngagedEvent(s.generatorNetId, s.player),
            static plugin => plugin.HasGeneratorEngagedSubscribers,
            static (plugin, value) => plugin.DispatchGeneratorEngagedTyped(value),
            "generator_engaged");
    }

    internal void GeneratorUnlocked(PlayerIncarnationIdentity player, uint generatorNetId)
    {
        Deliver((player, generatorNetId),
            static s => new GeneratorUnlockedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.generatorNetId),
            static plugin => plugin.HasGeneratorUnlockedSubscribers,
            static (plugin, value) => plugin.DispatchGeneratorUnlockedTyped(value),
            "generator_unlocked");
    }

    internal void GeneratorDoorToggled(PlayerIncarnationIdentity player, uint generatorNetId, bool flag)
    {
        Deliver((player, generatorNetId, flag),
            static s => new GeneratorDoorToggledEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.generatorNetId, s.flag),
            static plugin => plugin.HasGeneratorDoorToggledSubscribers,
            static (plugin, value) => plugin.DispatchGeneratorDoorToggledTyped(value),
            "generator_door_toggled");
    }

    internal void GeneratorActivationStopped(PlayerIncarnationIdentity player, uint generatorNetId, bool flag)
    {
        Deliver((player, generatorNetId, flag),
            static s => new GeneratorActivationStoppedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.generatorNetId, s.flag),
            static plugin => plugin.HasGeneratorActivationStoppedSubscribers,
            static (plugin, value) => plugin.DispatchGeneratorActivationStoppedTyped(value),
            "generator_activation_stopped");
    }

    internal void DoorInteracted(PlayerIncarnationIdentity player, uint doorNetId, int colliderId, bool opened) =>
        Deliver((player, doorNetId, colliderId, opened),
            static s => new DoorInteractedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.doorNetId, s.colliderId, s.opened),
            static plugin => plugin.HasDoorInteractedSubscribers,
            static (plugin, value) => plugin.DispatchDoorInteractedTyped(value),
            "door_interacted");

    internal void ElevatorUsed(PlayerIncarnationIdentity player, uint elevatorNetId, int colliderId) =>
        Deliver((player, elevatorNetId, colliderId),
            static s => new ElevatorUsedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.elevatorNetId, s.colliderId),
            static plugin => plugin.HasElevatorUsedSubscribers,
            static (plugin, value) => plugin.DispatchElevatorUsedTyped(value),
            "elevator_used");

    internal void LockerToggled(PlayerIncarnationIdentity player, uint lockerNetId, uint chamber, int colliderId, bool opened) =>
        Deliver((player, lockerNetId, chamber, colliderId, opened),
            static s => new LockerToggledEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.lockerNetId, s.chamber, s.colliderId, s.opened),
            static plugin => plugin.HasLockerToggledSubscribers,
            static (plugin, value) => plugin.DispatchLockerToggledTyped(value),
            "locker_toggled");

    internal void WarheadStarted(bool automatic) =>
        Deliver(automatic, static v => new WarheadStartedEvent(v),
            static plugin => plugin.HasWarheadStartedSubscribers,
            static (plugin, payload) => plugin.DispatchWarheadStartedTyped(payload), "warhead_started");

    internal void WarheadDetonated() =>
        Deliver(0, static _ => new WarheadDetonatedEvent(),
            static plugin => plugin.HasWarheadDetonatedSubscribers,
            static (plugin, payload) => plugin.DispatchWarheadDetonatedTyped(payload), "warhead_detonated");

    internal void WarheadCancelled(PlayerIdentityV1 value) =>
        Deliver(value, static v => new WarheadCancelledEvent(v.ConnectionId < 0 ? null : new PlayerIncarnationIdentity(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation)),
            static plugin => plugin.HasWarheadCancelledSubscribers,
            static (plugin, payload) => plugin.DispatchWarheadCancelledTyped(payload), "warhead_cancelled");

    internal void WarheadLeverToggled(WarheadLeverPostV1 value) =>
        Deliver(value, static v => new WarheadLeverToggledEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId, v.Actor.Incarnation, v.Panel, v.Enabled != 0),
            static plugin => plugin.HasWarheadLeverToggledSubscribers,
            static (plugin, payload) => plugin.DispatchWarheadLeverToggledTyped(payload), "warhead_lever_toggled");

    internal void WarheadPanelUnlocked(WarheadUnlockPostV1 value) =>
        Deliver(value, static v => new WarheadPanelUnlockedEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId, v.Actor.Incarnation, v.Panel),
            static plugin => plugin.HasWarheadPanelUnlockedSubscribers,
            static (plugin, payload) => plugin.DispatchWarheadPanelUnlockedTyped(payload), "warhead_panel_unlocked");

    internal void TeslaShocked(SessionTeslaShockedV1 value) =>
        Deliver(value, static v => new TeslaShockedEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId,
                v.Actor.Incarnation, v.GateNetId),
            static plugin => plugin.HasTeslaShockedSubscribers,
            static (plugin, payload) => plugin.DispatchTeslaShockedTyped(payload),
            "tesla_shocked");

    internal void DecontaminationPhaseChanged(SessionDecontaminationPhaseV1 value) =>
        Deliver(value, static v => new DecontaminationPhaseChangedEvent(v.PhaseIndex, v.Elapsed),
            static plugin => plugin.HasDecontaminationPhaseChangedSubscribers,
            static (plugin, payload) => plugin.DispatchDecontaminationPhaseChangedTyped(payload),
            "decontamination_phase_changed");
}
