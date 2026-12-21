namespace SLForge.Host.Game;

public sealed partial class GameNotifications
{
    internal void JailbirdAttacked(ItemPostPayloads.JailbirdAttacked value) =>
        Deliver(value, static row => row.ToEvent(),
            static plugin => plugin.EventChannels.JailbirdAttackedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.JailbirdAttackedChannel.Publish(payload), "jailbird_attacked");

    internal void JailbirdExploded(ItemPostPayloads.JailbirdExploded value) =>
        Deliver(value, static row => row.ToEvent(),
            static plugin => plugin.EventChannels.JailbirdExplodedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.JailbirdExplodedChannel.Publish(payload), "jailbird_exploded");

    internal void MicroHidExploded(ItemPostPayloads.MicroHidExploded value) =>
        Deliver(value, static row => row.ToEvent(),
            static plugin => plugin.EventChannels.MicroHidExplodedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.MicroHidExplodedChannel.Publish(payload), "microhid_exploded");

    internal void MicroHidWindDown(ItemPostPayloads.MicroHidWindDown value) =>
        Deliver(value, static row => row.ToEvent(),
            static plugin => plugin.EventChannels.MicroHidWindDownChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.MicroHidWindDownChannel.Publish(payload), "microhid_wind_down");
}
