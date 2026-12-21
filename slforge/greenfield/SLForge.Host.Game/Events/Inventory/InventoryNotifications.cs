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
    internal void ItemPickedUp(PlayerIncarnationIdentity player, uint serial, ItemTypeId itemType, uint pickupNetId,
        bool fromLocker, ItemPickupSource source)
    {
        Deliver((player, serial, itemType, pickupNetId, fromLocker, source),
            static s => new ItemPickedUpEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation,
                s.serial, s.itemType, s.pickupNetId, s.fromLocker, s.source),
            static plugin => plugin.HasItemPickedUpSubscribers,
            static (plugin, value) => plugin.DispatchItemPickedUpTyped(value),
            "item_picked_up", eager: true);
    }

    internal void ItemDropped(PlayerIncarnationIdentity player, uint serial, ItemTypeId itemType,
        uint pickupNetId, ItemDropReason reason)
    {
        Deliver((player, serial, itemType, pickupNetId, reason),
            static s => new ItemDroppedEvent(s.player.ConnectionId, s.player.NetId, s.player.PlayerId, s.player.Incarnation,
                s.serial, s.itemType, s.pickupNetId, s.reason),
            static plugin => plugin.HasItemDroppedSubscribers,
            static (plugin, value) => plugin.DispatchItemDroppedTyped(value),
            "item_dropped");
    }

    internal void ItemUseCompleted(ItemUseCompletedV1 value, string? id, string? snapshot) =>
        Deliver((value, id, snapshot), static v => new ItemUseCompletedEvent(v.value.ConnectionId,
                v.value.NetId, v.value.PlayerId, v.value.Incarnation, v.value.Serial,
                (SLForge.SDK.Features.Items.ItemTypeId)v.value.ItemType, v.id, v.snapshot,
                v.value.InstanceGeneration, v.value.TypeGeneration),
            static plugin => plugin.HasItemUseCompletedSubscribers,
            static (plugin, payload) => plugin.DispatchItemUseCompletedTyped(payload), "item_use_completed");

    internal void ItemSelected(ItemSelectedPostV1 value) =>
        Deliver(value, static v => new ItemSelectedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.PreviousSerial, (SLForge.SDK.Features.Items.ItemTypeId)v.PreviousType, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType),
            static plugin => plugin.HasItemSelectedSubscribers,
            static (plugin, payload) => plugin.DispatchItemSelectedTyped(payload), "item_selected");

    internal void ItemRemoved(ItemRemovedPostV1 value) =>
        Deliver(value, static v => new ItemRemovedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType, (ItemRemovalCause)v.Cause),
            static plugin => plugin.HasItemRemovedSubscribers,
            static (plugin, payload) => plugin.DispatchItemRemovedTyped(payload), "item_removed");

    internal void ItemUseStarted(ItemUsePostV1 value) =>
        Deliver(value, static v => new ItemUseStartedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType),
            static plugin => plugin.HasItemUseStartedSubscribers,
            static (plugin, payload) => plugin.DispatchItemUseStartedTyped(payload), "item_use_started");

    internal void ItemUseActivated(ItemUsePostV1 value) =>
        Deliver(value, static v => new ItemUseActivatedEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType),
            static plugin => plugin.HasItemUseActivatedSubscribers,
            static (plugin, payload) => plugin.DispatchItemUseActivatedTyped(payload), "item_use_activated");

    internal void ItemUseCancelled(ItemUsePostV1 value) =>
        Deliver(value, static v => new ItemUseCancelledEvent(v.ConnectionId, v.NetId, v.PlayerId,
                v.Incarnation, v.Serial, (SLForge.SDK.Features.Items.ItemTypeId)v.ItemType),
            static plugin => plugin.HasItemUseCancelledSubscribers,
            static (plugin, payload) => plugin.DispatchItemUseCancelledTyped(payload), "item_use_cancelled");

    internal void ThrowableThrown(ThrowableThrownPostV1 value) =>
        Deliver(value, static v => new ThrowableThrownEvent(v.Actor.ConnectionId, v.Actor.NetId,
                v.Actor.PlayerId, v.Actor.Incarnation, v.Serial, (ItemTypeId)v.ItemType,
                v.ProjectileNetId, v.Full == 1, v.Cooked == 1),
            static plugin => plugin.HasThrowableThrownSubscribers,
            static (plugin, payload) => plugin.DispatchThrowableThrownTyped(payload),
            "throwable_thrown");

    internal void GrenadeExploded(GrenadeExplodedPostV1 value) =>
        Deliver(value, static v => new GrenadeExplodedEvent(
                v.Attacker.ConnectionId < 0 ? null : new PlayerIncarnationIdentity(v.Attacker.ConnectionId,
                    v.Attacker.NetId, v.Attacker.PlayerId, v.Attacker.Incarnation),
                new System.Numerics.Vector3(v.PositionX, v.PositionY, v.PositionZ)),
            static plugin => plugin.HasGrenadeExplodedSubscribers,
            static (plugin, payload) => plugin.DispatchGrenadeExplodedTyped(payload),
            "grenade_exploded");
}
