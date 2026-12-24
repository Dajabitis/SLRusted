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
    internal void PocketDimensionCaptured(PocketCapturePostV1 value) =>
        Deliver(value, static v => new PocketDimensionCapturedEvent(v.Victim.ConnectionId, v.Victim.NetId, v.Victim.PlayerId, v.Victim.Incarnation,
                v.Attacker.ConnectionId == -1 ? null : v.Attacker.ConnectionId,
                v.Attacker.NetId, v.Attacker.PlayerId, v.Attacker.Incarnation),
            static plugin => plugin.EventChannels.PocketDimensionCapturedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.PocketDimensionCapturedChannel.Publish(payload), "pocket_dimension_captured");

    internal void PocketDimensionEscaped(PlayerIdentityV1 value) =>
        Deliver(value, static v => new PocketDimensionEscapedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation),
            static plugin => plugin.EventChannels.PocketDimensionEscapedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.PocketDimensionEscapedChannel.Publish(payload), "pocket_dimension_escaped");

    internal void PocketDimensionFailed(PlayerIdentityV1 value) =>
        Deliver(value, static v => new PocketDimensionFailedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation),
            static plugin => plugin.EventChannels.PocketDimensionFailedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.PocketDimensionFailedChannel.Publish(payload), "pocket_dimension_failed");

    internal void Scp914Activated(SLForge.Greenfield.Wire.Scp914Activated value) =>
        Deliver(value, static v => new Scp914ActivatedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation, (Scp914Setting)v.Setting),
            static plugin => plugin.EventChannels.Scp914ActivatedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.Scp914ActivatedChannel.Publish(payload), "scp914_activated");

    internal void Scp914KnobChanged(SLForge.Greenfield.Wire.Scp914KnobChanged value) =>
        Deliver(value, static v => new Scp914KnobChangedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation, (Scp914Setting)v.Previous, (Scp914Setting)v.Current),
            static plugin => plugin.EventChannels.Scp914KnobChangedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.Scp914KnobChangedChannel.Publish(payload), "scp914_knob_changed");

    internal void Scp914CycleCompleted(SLForge.Greenfield.Wire.Scp914CycleCompleted value) =>
        Deliver(value, static v => new Scp914CycleCompletedEvent(v.ConnectionId == -1 ? null : new PlayerIncarnationIdentity(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation), (Scp914Setting)v.Setting, v.Mode),
            static plugin => plugin.EventChannels.Scp914CycleCompletedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.Scp914CycleCompletedChannel.Publish(payload), "scp914_cycle_completed");

    internal void AbilityUsed(SessionAbilityUsedV1 value) =>
        Deliver(value, static v => new AbilityUsedEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId,
                v.Actor.Incarnation, (RoleTypeId)v.Role, v.AbilityIndex),
            static plugin => plugin.EventChannels.AbilityUsedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.AbilityUsedChannel.Publish(payload),
            "ability_used");
}
