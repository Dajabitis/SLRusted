using SLForge.Greenfield.Wire;
using SLForge.SDK.Events;

namespace SLForge.Host.Game;

/// <summary>Value-only decoding of a committed SCP-049 conversion.</summary>
internal readonly record struct Scp049ResurrectionPostPayload(
    PlayerIncarnationIdentity Doctor, PlayerIncarnationIdentity Revived)
{
    internal Scp049ResurrectionCompletedEvent ToEvent() => new(Doctor, Revived);

    internal static bool TryDecode(PlayerIdentityV1 doctor, PlayerIdentityV1 revived,
        out Scp049ResurrectionPostPayload payload)
    {
        payload = default;
        if (!IsComplete(doctor) || !IsComplete(revived)) return false;
        payload = new Scp049ResurrectionPostPayload(CopyIdentity(doctor), CopyIdentity(revived));
        return true;
    }

    // Named validates each copied identity independently. Complete is not a
    // fresh-life resolution or capability and does not require PlayerId > 0.
    private static bool IsComplete(PlayerIdentityV1 raw) =>
        raw.ConnectionId != -1 && raw.NetId != 0 && raw.Incarnation != 0 && raw.Reserved == 0;

    private static PlayerIncarnationIdentity CopyIdentity(PlayerIdentityV1 raw) =>
        new(raw.ConnectionId, raw.NetId, raw.PlayerId, raw.Incarnation);
}
