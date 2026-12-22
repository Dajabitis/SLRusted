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
            static plugin => plugin.EventChannels.IntercomUsageStartedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.IntercomUsageStartedChannel.Publish(payload), "intercom_usage_started");

    internal void IntercomUsageEnded() =>
        Deliver(0, static _ => new IntercomUsageEndedEvent(),
            static plugin => plugin.EventChannels.IntercomUsageEndedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.IntercomUsageEndedChannel.Publish(payload), "intercom_usage_ended");

    internal void VoiceChannelChanged(VoiceChannelChangedPostV1 value) =>
        Deliver(value, static v => new VoiceChannelChangedEvent(v.Actor.ConnectionId, v.Actor.NetId,
                v.Actor.PlayerId, v.Actor.Incarnation, (VoiceChannel)v.Channel),
            static plugin => plugin.EventChannels.VoiceChannelChangedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.VoiceChannelChangedChannel.Publish(payload),
            "voice_channel_changed");

    internal void MuteFlagsChanged(MuteFlagsChangedPostV1 value) =>
        Deliver(value, static v => new MuteFlagsChangedEvent(v.Actor.ConnectionId, v.Actor.NetId,
                v.Actor.PlayerId, v.Actor.Incarnation, (SLForge.SDK.Features.Players.VoiceMuteFlags)v.Flags),
            static plugin => plugin.EventChannels.MuteFlagsChangedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.MuteFlagsChangedChannel.Publish(payload),
            "mute_flags_changed");

    internal void VoiceStartedTransmitting(PlayerIdentityV1 value) =>
        Deliver(value, static v => new VoiceStartedTransmittingEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation),
            static plugin => plugin.EventChannels.VoiceStartedTransmittingChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.VoiceStartedTransmittingChannel.Publish(payload),
            "voice_started_transmitting");

    internal void LandlineUsed(LocalObservationPayloads.Landline value) =>
        Deliver(value, static v => v.ToEvent(),
            static plugin => plugin.EventChannels.LandlineUsedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.LandlineUsedChannel.Publish(payload),
            "landline_used");
}
