using SLForge.Greenfield.Wire;
using SLForge.SDK.Events;

namespace SLForge.Host.Game;

/// <summary>Value-only decoding of committed item facts. No owner, resolver, offer or native layout.</summary>
internal static class ItemPostPayloads
{
    internal readonly record struct ItemSubject(PlayerIncarnationIdentity Actor, ushort Serial);

    internal readonly record struct JailbirdAttacked(ItemSubject Item, bool Charged, bool HitPlayer, float Damage)
    {
        internal JailbirdAttackedEvent ToEvent() => new(Item.Actor.ConnectionId, Item.Actor.NetId,
            Item.Actor.PlayerId, Item.Actor.Incarnation, Item.Serial, Charged, HitPlayer, Damage);
    }

    internal readonly record struct JailbirdExploded(ItemSubject Item)
    {
        internal JailbirdExplodedEvent ToEvent() => new(Item.Actor.ConnectionId, Item.Actor.NetId,
            Item.Actor.PlayerId, Item.Actor.Incarnation, Item.Serial);
    }

    internal readonly record struct MicroHidExploded(ItemSubject Item)
    {
        internal MicroHidExplodedEvent ToEvent() => new(Item.Actor.ConnectionId, Item.Actor.NetId,
            Item.Actor.PlayerId, Item.Actor.Incarnation, Item.Serial);
    }

    internal readonly record struct MicroHidWindDown(ItemSubject Item, float Readiness)
    {
        internal MicroHidWindDownEvent ToEvent() => new(Item.Actor.ConnectionId, Item.Actor.NetId,
            Item.Actor.PlayerId, Item.Actor.Incarnation, Item.Serial, Readiness);
    }

    internal static bool TryJailbirdAttacked(PlayerIdentityV1 actor, uint serial, int charged, int hitPlayer,
        float damage, out JailbirdAttacked payload)
    {
        payload = default;
        if (charged is not (0 or 1) || hitPlayer is not (0 or 1) || !float.IsFinite(damage) || damage < 0 ||
            !TrySubject(actor, serial, out var item)) return false;
        payload = new JailbirdAttacked(item, charged == 1, hitPlayer == 1, damage);
        return true;
    }

    // These are independently typed observations: the old Named NativeItemUse
    // item-type discriminator has no purpose in either dedicated value.
    internal static bool TryJailbirdExploded(PlayerIdentityV1 actor, uint serial, out JailbirdExploded payload)
    {
        payload = default;
        if (!TrySubject(actor, serial, out var item)) return false;
        payload = new JailbirdExploded(item);
        return true;
    }

    internal static bool TryMicroHidExploded(PlayerIdentityV1 actor, uint serial, out MicroHidExploded payload)
    {
        payload = default;
        if (!TrySubject(actor, serial, out var item)) return false;
        payload = new MicroHidExploded(item);
        return true;
    }

    internal static bool TryMicroHidWindDown(PlayerIdentityV1 actor, uint serial, float readiness,
        out MicroHidWindDown payload)
    {
        payload = default;
        if (!float.IsFinite(readiness) || readiness is < 0 or > 1 ||
            !TrySubject(actor, serial, out var item)) return false;
        payload = new MicroHidWindDown(item, readiness);
        return true;
    }

    private static bool TrySubject(PlayerIdentityV1 raw, uint serial, out ItemSubject value)
    {
        value = default;
        if (raw.ConnectionId == -1 || raw.Reserved != 0 || serial > ushort.MaxValue) return false;
        value = new ItemSubject(new PlayerIncarnationIdentity(raw.ConnectionId, raw.NetId, raw.PlayerId,
            raw.Incarnation), (ushort)serial);
        return true;
    }
}
