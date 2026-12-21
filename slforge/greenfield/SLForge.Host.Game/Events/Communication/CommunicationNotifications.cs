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
    internal void IntercomUsageStarted(PlayerIdentityV1 value) =>
        Deliver(value, static v => new IntercomUsageStartedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation),
            static plugin => plugin.HasIntercomUsageStartedSubscribers,
            static (plugin, payload) => plugin.DispatchIntercomUsageStartedTyped(payload), "intercom_usage_started");

    internal void IntercomUsageEnded() =>
        Deliver(0, static _ => new IntercomUsageEndedEvent(),
            static plugin => plugin.HasIntercomUsageEndedSubscribers,
            static (plugin, payload) => plugin.DispatchIntercomUsageEndedTyped(payload), "intercom_usage_ended");

    internal void VoiceChannelChanged(VoiceChannelChangedPostV1 value) =>
        Deliver(value, static v => new VoiceChannelChangedEvent(v.Actor.ConnectionId, v.Actor.NetId,
                v.Actor.PlayerId, v.Actor.Incarnation, (VoiceChannel)v.Channel),
            static plugin => plugin.HasVoiceChannelChangedSubscribers,
            static (plugin, payload) => plugin.DispatchVoiceChannelChangedTyped(payload),
            "voice_channel_changed");

    internal void MuteFlagsChanged(MuteFlagsChangedPostV1 value) =>
        Deliver(value, static v => new MuteFlagsChangedEvent(v.Actor.ConnectionId, v.Actor.NetId,
                v.Actor.PlayerId, v.Actor.Incarnation, (SLForge.SDK.Features.Players.VoiceMuteFlags)v.Flags),
            static plugin => plugin.HasMuteFlagsChangedSubscribers,
            static (plugin, payload) => plugin.DispatchMuteFlagsChangedTyped(payload),
            "mute_flags_changed");

    internal void VoiceStartedTransmitting(PlayerIdentityV1 value) =>
        Deliver(value, static v => new VoiceStartedTransmittingEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation),
            static plugin => plugin.HasVoiceStartedTransmittingSubscribers,
            static (plugin, payload) => plugin.DispatchVoiceStartedTransmittingTyped(payload),
            "voice_started_transmitting");

    internal void LandlineUsed(LocalObservationPayloads.Landline value) =>
        Deliver(value, static v => v.ToEvent(),
            static plugin => plugin.HasLandlineUsedSubscribers,
            static (plugin, payload) => plugin.DispatchLandlineUsedTyped(payload),
            "landline_used");
}
