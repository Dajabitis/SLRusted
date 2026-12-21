namespace SLForge.Host.Game;

public sealed partial class GameNotifications
{
    internal void CassieAnnouncementQueued(CassieRadioPayloads.Cassie value) =>
        Deliver(value, static row => row.ToEvent(),
            static plugin => plugin.HasCassieAnnouncementQueuedSubscribers,
            static (plugin, payload) => plugin.DispatchCassieAnnouncementQueuedTyped(payload),
            "cassie_announcement_queued", eager: false);

    internal void RadioToggled(CassieRadioPayloads.Radio value) =>
        Deliver(value, static row => row.ToEvent(),
            static plugin => plugin.HasRadioToggledSubscribers,
            static (plugin, payload) => plugin.DispatchRadioToggledTyped(payload),
            "radio_toggled", eager: false);
}
