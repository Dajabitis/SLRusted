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
            static plugin => plugin.EventChannels.GeneratorStartedChannel.HasSubscribers,
            static (plugin, value) => plugin.EventChannels.GeneratorStartedChannel.Publish(value),
            "generator_started");
    }

    internal void GeneratorEngaged(PlayerIncarnationIdentity? player, uint generatorNetId)
    {
        Deliver((player, generatorNetId),
            static s => new GeneratorEngagedEvent(s.generatorNetId, s.player),
            static plugin => plugin.EventChannels.GeneratorEngagedChannel.HasSubscribers,
            static (plugin, value) => plugin.EventChannels.GeneratorEngagedChannel.Publish(value),
            "generator_engaged");
    }

    internal void GeneratorUnlocked(PlayerIncarnationIdentity player, uint generatorNetId)
    {
        Deliver((player, generatorNetId),
            static s => new GeneratorUnlockedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.generatorNetId),
            static plugin => plugin.EventChannels.GeneratorUnlockedChannel.HasSubscribers,
            static (plugin, value) => plugin.EventChannels.GeneratorUnlockedChannel.Publish(value),
            "generator_unlocked");
    }

    internal void GeneratorDoorToggled(PlayerIncarnationIdentity player, uint generatorNetId, bool flag)
    {
        Deliver((player, generatorNetId, flag),
            static s => new GeneratorDoorToggledEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.generatorNetId, s.flag),
            static plugin => plugin.EventChannels.GeneratorDoorToggledChannel.HasSubscribers,
            static (plugin, value) => plugin.EventChannels.GeneratorDoorToggledChannel.Publish(value),
            "generator_door_toggled");
    }

    internal void GeneratorActivationStopped(PlayerIncarnationIdentity player, uint generatorNetId, bool flag)
    {
        Deliver((player, generatorNetId, flag),
            static s => new GeneratorActivationStoppedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.generatorNetId, s.flag),
            static plugin => plugin.EventChannels.GeneratorActivationStoppedChannel.HasSubscribers,
            static (plugin, value) => plugin.EventChannels.GeneratorActivationStoppedChannel.Publish(value),
            "generator_activation_stopped");
    }

    internal void DoorInteracted(PlayerIncarnationIdentity player, uint doorNetId, int colliderId, bool opened) =>
        Deliver((player, doorNetId, colliderId, opened),
            static s => new DoorInteractedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.doorNetId, s.colliderId, s.opened),
            static plugin => plugin.EventChannels.DoorInteractedChannel.HasSubscribers,
            static (plugin, value) => plugin.EventChannels.DoorInteractedChannel.Publish(value),
            "door_interacted");

    internal void ElevatorUsed(PlayerIncarnationIdentity player, uint elevatorNetId, int colliderId) =>
        Deliver((player, elevatorNetId, colliderId),
            static s => new ElevatorUsedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.elevatorNetId, s.colliderId),
            static plugin => plugin.EventChannels.ElevatorUsedChannel.HasSubscribers,
            static (plugin, value) => plugin.EventChannels.ElevatorUsedChannel.Publish(value),
            "elevator_used");

    internal void LockerToggled(PlayerIncarnationIdentity player, uint lockerNetId, uint chamber, int colliderId, bool opened) =>
        Deliver((player, lockerNetId, chamber, colliderId, opened),
            static s => new LockerToggledEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation, s.lockerNetId, s.chamber, s.colliderId, s.opened),
            static plugin => plugin.EventChannels.LockerToggledChannel.HasSubscribers,
            static (plugin, value) => plugin.EventChannels.LockerToggledChannel.Publish(value),
            "locker_toggled");

    internal void WarheadStarted(bool automatic) =>
        Deliver(automatic, static v => new WarheadStartedEvent(v),
            static plugin => plugin.EventChannels.WarheadStartedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.WarheadStartedChannel.Publish(payload), "warhead_started");

    internal void WarheadDetonated() =>
        Deliver(0, static _ => new WarheadDetonatedEvent(),
            static plugin => plugin.EventChannels.WarheadDetonatedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.WarheadDetonatedChannel.Publish(payload), "warhead_detonated");

    internal void WarheadCancelled(PlayerIdentityV1 value) =>
        Deliver(value, static v => new WarheadCancelledEvent(v.ConnectionId == -1 ? null : new PlayerIncarnationIdentity(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation)),
            static plugin => plugin.EventChannels.WarheadCancelledChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.WarheadCancelledChannel.Publish(payload), "warhead_cancelled");

    internal void WarheadLeverToggled(WarheadLeverPostV1 value) =>
        Deliver(value, static v => new WarheadLeverToggledEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId, v.Actor.Incarnation, v.Panel, v.Enabled != 0),
            static plugin => plugin.EventChannels.WarheadLeverToggledChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.WarheadLeverToggledChannel.Publish(payload), "warhead_lever_toggled");

    internal void WarheadPanelUnlocked(WarheadUnlockPostV1 value) =>
        Deliver(value, static v => new WarheadPanelUnlockedEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId, v.Actor.Incarnation, v.Panel),
            static plugin => plugin.EventChannels.WarheadPanelUnlockedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.WarheadPanelUnlockedChannel.Publish(payload), "warhead_panel_unlocked");

    internal void TeslaShocked(SessionTeslaShockedV1 value) =>
        Deliver(value, static v => new TeslaShockedEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId,
                v.Actor.Incarnation, v.GateNetId),
            static plugin => plugin.EventChannels.TeslaShockedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.TeslaShockedChannel.Publish(payload),
            "tesla_shocked");

    internal void DecontaminationPhaseChanged(SessionDecontaminationPhaseV1 value) =>
        Deliver(value, static v => new DecontaminationPhaseChangedEvent(v.PhaseIndex, v.Elapsed),
            static plugin => plugin.EventChannels.DecontaminationPhaseChangedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.DecontaminationPhaseChangedChannel.Publish(payload),
            "decontamination_phase_changed");
}
