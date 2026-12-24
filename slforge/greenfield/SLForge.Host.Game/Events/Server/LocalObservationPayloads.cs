using SLForge.Greenfield.Wire;
using SLForge.SDK.Events;

namespace SLForge.Host.Game;

/// <summary>Value-only validation/materialization for committed observations; no offer or FFI registration.</summary>
internal static class LocalObservationPayloads
{
    // These are normal managed values, not unmanaged layout definitions. The future
    // generated ingress unpacks exact fields into these values after owner admission.
    internal readonly record struct TargetFields(uint RawNetId, int ConnectionId, int PlayerId, ulong Incarnation);
    internal readonly record struct TargetSelection(uint RawNetId, PlayerIncarnationIdentity? Identity);

    internal readonly record struct Landline(PlayerIncarnationIdentity Actor, uint PhoneNetId, LandlinePhoneState State)
    {
        internal LandlineUsedEvent ToEvent() => new(Actor.ConnectionId, Actor.NetId,
            Actor.PlayerId, Actor.Incarnation, PhoneNetId, State);
    }

    internal readonly record struct Spectating(PlayerIncarnationIdentity Observer, TargetSelection Previous,
        TargetSelection Current)
    {
        internal SpectatingTargetChangedEvent ToEvent() => new(Observer.ConnectionId, Observer.NetId,
            Observer.PlayerId, Observer.Incarnation, Previous.RawNetId, Current.RawNetId,
            Current.Identity, Previous.Identity);
    }

    internal static bool TryLandline(PlayerIdentityV1 actor, uint phoneNetId, int state, out Landline payload)
    {
        payload = default;
        if (!TryActor(actor, out var identity) || state is < 0 or > 5) return false;
        payload = new Landline(identity, phoneNetId, (LandlinePhoneState)state);
        return true;
    }

    internal static bool TrySpectating(PlayerIdentityV1 observer, TargetFields previous, TargetFields current,
        out Spectating payload)
    {
        payload = default;
        if (!TryActor(observer, out var identity) ||
            !TryTarget(previous, out var prior) || !TryTarget(current, out var next)) return false;
        payload = new Spectating(identity, prior, next);
        return true;
    }

    private static bool TryActor(PlayerIdentityV1 raw, out PlayerIncarnationIdentity value)
    {
        value = default;
        // Missing identity fields do not suppress a committed fact or authorize a lookup.
        if (raw.ConnectionId == -1 || raw.Reserved != 0) return false;
        value = new PlayerIncarnationIdentity(raw.ConnectionId, raw.NetId, raw.PlayerId, raw.Incarnation);
        return true;
    }

    private static bool TryTarget(TargetFields raw, out TargetSelection value)
    {
        value = default;
        if (raw.ConnectionId == -1)
        {
            if (raw.PlayerId != 0 || raw.Incarnation != 0) return false;
            value = new TargetSelection(raw.RawNetId, null);
            return true;
        }
        if (raw.ConnectionId == -1) return false;
        value = new TargetSelection(raw.RawNetId,
            new PlayerIncarnationIdentity(raw.ConnectionId, raw.RawNetId, raw.PlayerId, raw.Incarnation));
        return true;
    }
}
