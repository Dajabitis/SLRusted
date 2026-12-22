namespace SLForge.Host.Game;

public sealed partial class GameNotifications
{
    internal void CassieAnnouncementQueued(CassieRadioPayloads.Cassie value) =>
        Deliver(value, static row => row.ToEvent(),
            static plugin => plugin.EventChannels.CassieAnnouncementQueuedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.CassieAnnouncementQueuedChannel.Publish(payload),
            "cassie_announcement_queued");

    internal void RadioToggled(CassieRadioPayloads.Radio value) =>
        Deliver(value, static row => row.ToEvent(),
            static plugin => plugin.EventChannels.RadioToggledChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.RadioToggledChannel.Publish(payload),
            "radio_toggled");
}
