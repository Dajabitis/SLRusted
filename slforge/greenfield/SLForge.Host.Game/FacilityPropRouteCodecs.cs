using SLForge.Greenfield.Wire;

namespace SLForge.Host.Game;

/// <summary>Scalar-only decoding after owner admission; deliberately not an unmanaged ingress.</summary>
internal static class FacilityPropRouteCodecs
{
    internal static NotificationStatus AdminToy(GameNotifications notifications, PlayerIdentityV1 actor,
        uint toyNetId, int colliderId, int permitted, int destroyed)
    {
        if (actor.Reserved != 0 ||
            !FacilityPropPayloads.TryAdminToy(actor.ConnectionId, actor.NetId, actor.PlayerId,
                actor.Incarnation, toyNetId, colliderId, permitted, destroyed, out var payload))
            return NotificationStatus.InvalidInput;
        notifications.AdminToyInteracted(payload);
        return NotificationStatus.Ok;
    }

    internal static NotificationStatus AudioLog(GameNotifications notifications, uint audioLogNetId)
    {
        if (!FacilityPropPayloads.TryAudioLog(audioLogNetId, out var payload))
            return NotificationStatus.InvalidInput;
        notifications.AudioLogPlaybackStarted(payload);
        return NotificationStatus.Ok;
    }
}

public sealed partial class GameNotifications
{
    internal void AdminToyInteracted(FacilityPropPayloads.AdminToy value) =>
        Deliver(value, static row => row.ToEvent(),
            static plugin => plugin.HasAdminToyInteractedSubscribers,
            static (plugin, payload) => plugin.DispatchAdminToyInteractedTyped(payload),
            "admin_toy_interacted", eager: false);

    internal void AudioLogPlaybackStarted(FacilityPropPayloads.AudioLog value) =>
        Deliver(value, static row => row.ToEvent(),
            static plugin => plugin.HasAudioLogPlaybackStartedSubscribers,
            static (plugin, payload) => plugin.DispatchAudioLogPlaybackStartedTyped(payload),
            "audio_log_playback_started", eager: false);
}
