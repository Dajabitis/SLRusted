namespace SLForge.Host.Game;

public sealed partial class GameNotifications
{
    internal void JailbirdAttacked(ItemPostPayloads.JailbirdAttacked value) =>
        Deliver(value, static row => row.ToEvent(),
            static plugin => plugin.HasJailbirdAttackedSubscribers,
            static (plugin, payload) => plugin.DispatchJailbirdAttackedTyped(payload), "jailbird_attacked", eager: false);

    internal void JailbirdExploded(ItemPostPayloads.JailbirdExploded value) =>
        Deliver(value, static row => row.ToEvent(),
            static plugin => plugin.HasJailbirdExplodedSubscribers,
            static (plugin, payload) => plugin.DispatchJailbirdExplodedTyped(payload), "jailbird_exploded", eager: false);

    internal void MicroHidExploded(ItemPostPayloads.MicroHidExploded value) =>
        Deliver(value, static row => row.ToEvent(),
            static plugin => plugin.HasMicroHidExplodedSubscribers,
            static (plugin, payload) => plugin.DispatchMicroHidExplodedTyped(payload), "microhid_exploded", eager: false);

    internal void MicroHidWindDown(ItemPostPayloads.MicroHidWindDown value) =>
        Deliver(value, static row => row.ToEvent(),
            static plugin => plugin.HasMicroHidWindDownSubscribers,
            static (plugin, payload) => plugin.DispatchMicroHidWindDownTyped(payload), "microhid_wind_down", eager: false);
}
