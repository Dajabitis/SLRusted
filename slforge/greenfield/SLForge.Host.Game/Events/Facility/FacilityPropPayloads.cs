using SLForge.SDK.Events;

namespace SLForge.Host.Game;

/// <summary>Value-only materialization of committed interactions with two existing facility props.</summary>
internal static class FacilityPropPayloads
{
    internal readonly record struct AdminToy(PlayerIncarnationIdentity Actor, uint ToyNetId, int ColliderId,
        bool Permitted, bool Destroyed)
    {
        internal AdminToyInteractedEvent ToEvent() => new(Actor.ConnectionId, Actor.NetId, Actor.PlayerId,
            Actor.Incarnation, ToyNetId, ColliderId, Permitted, Destroyed);
    }

    internal readonly record struct AudioLog(uint NetId)
    {
        internal AudioLogPlaybackStartedEvent ToEvent() => new(NetId);
    }

    internal static bool TryAdminToy(int connectionId, uint actorNetId, int playerId, ulong incarnation,
        uint toyNetId, int colliderId, int permitted, int destroyed, out AdminToy payload)
    {
        payload = default;
        if (connectionId == -1 || permitted is < 0 or > 1 || destroyed is < 0 or > 1) return false;

        // Preserve the copied identity and the two independent facts. A denied interaction
        // does not imply the interaction was never handled by the stock subsystem.
        payload = new AdminToy(new PlayerIncarnationIdentity(connectionId, actorNetId, playerId, incarnation),
            toyNetId, colliderId, permitted == 1, destroyed == 1);
        return true;
    }

    internal static bool TryAudioLog(uint netId, out AudioLog payload)
    {
        payload = default;
        if (netId == 0) return false;
        payload = new AudioLog(netId);
        return true;
    }
}
