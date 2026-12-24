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
    public void FirearmAdsChanged(PlayerIncarnationIdentity player, ushort serial, int itemType, bool aimed)
    {
        if (player.ConnectionId == -1 || !player.IsComplete) throw new ArgumentException("Firearm ADS requires a live player identity.", nameof(player));
        Deliver((player, serial, itemType, aimed),
            static state => new FirearmAdsChangedEvent(state.player, state.serial, state.itemType, state.aimed),
            static plugin => plugin.EventChannels.FirearmAdsChangedChannel.HasSubscribers,
            static (plugin, value) => plugin.EventChannels.FirearmAdsChangedChannel.Publish(value),
            "firearm_ads_changed");
    }

    internal void AttachmentChanged(AttachmentChangedPostV1 value) =>
        Deliver(value, static v => new AttachmentChangedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType, v.OldCode, v.NewCode),
            static plugin => plugin.EventChannels.AttachmentChangedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.AttachmentChangedChannel.Publish(payload), "attachment_changed");

    internal void ReloadStarted(ReloadPostV1 value) =>
        Deliver(value, static v => new ReloadStartedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType, v.Unloading != 0),
            static plugin => plugin.EventChannels.Reload.StartedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.Reload.StartedChannel.Publish(payload), "reload_started");

    internal void ReloadCompleted(ReloadPostV1 value) =>
        Deliver(value, static v => new ReloadCompletedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType, v.Unloading != 0),
            static plugin => plugin.EventChannels.Reload.CompletedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.Reload.CompletedChannel.Publish(payload), "reload_completed");

    internal void ReloadCancelled(ReloadPostV1 value) =>
        Deliver(value, static v => new ReloadCancelledEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType, v.Unloading != 0),
            static plugin => plugin.EventChannels.Reload.CancelledChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.Reload.CancelledChannel.Publish(payload), "reload_cancelled");

    internal void ShotFired(ShotFiredPostV1 value) =>
        Deliver(value, static v => new ShotFiredEvent(v.Actor.ConnectionId, v.Actor.NetId,
                v.Actor.PlayerId, v.Actor.Incarnation, v.Serial, (ItemTypeId)v.ItemType,
                (ItemTypeId)v.AmmoType, v.Bullets),
            static plugin => plugin.EventChannels.ShotFiredChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.ShotFiredChannel.Publish(payload),
            "shot_fired");

    internal void DryFired(DryFiredPostV1 value) =>
        Deliver(value, static v => new DryFiredEvent(v.Actor.ConnectionId, v.Actor.NetId,
                v.Actor.PlayerId, v.Actor.Incarnation, v.Serial, (ItemTypeId)v.ItemType),
            static plugin => plugin.EventChannels.DryFiredChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.DryFiredChannel.Publish(payload),
            "dry_fired");
}
