using System.Text;
using SLForge.SDK.Events;

namespace SLForge.Host.Game;

/// <summary>Value-only validation/materialization for committed CASSIE and radio observations.</summary>
internal static class CassieRadioPayloads
{
    internal const int CassieMaxUtf8Bytes = 65_536;
    private static readonly UTF8Encoding StrictUtf8 = new(false, true);

    internal readonly record struct Cassie(string Content, bool Background, CassieSubtitleMode Mode, float Priority)
    {
        internal CassieAnnouncementQueuedEvent ToEvent() => new(Content, Background, Mode, Priority);
    }

    internal readonly record struct Radio(PlayerIncarnationIdentity Actor, uint Serial, bool Enabled, RadioRange Range)
    {
        internal RadioToggledEvent ToEvent() => new(Actor.ConnectionId, Actor.NetId, Actor.PlayerId,
            Actor.Incarnation, Serial, Enabled, Range);
    }

    // Caller will admit owner/pointer/extent before supplying a span. The decoder owns the
    // copied text, so no reference into borrowed native memory can escape the callback.
    internal static bool TryCassie(ReadOnlySpan<byte> content, int background, int mode, float priority,
        out Cassie payload)
    {
        payload = default;
        if (content.Length > CassieMaxUtf8Bytes || background is < 0 or > 1 || mode is < 0 or > 3 ||
            !float.IsFinite(priority)) return false;
        string decoded;
        try
        {
            decoded = content.IsEmpty ? string.Empty : StrictUtf8.GetString(content);
        }
        catch (DecoderFallbackException)
        {
            return false;
        }
        payload = new Cassie(decoded, background == 1, (CassieSubtitleMode)mode, priority);
        return true;
    }

    internal static bool TryRadio(int connectionId, uint netId, int playerId, ulong incarnation,
        uint serial, int enabled, int range, out Radio payload)
    {
        payload = default;
        if (connectionId < 0 || serial > ushort.MaxValue || enabled is < 0 or > 1 ||
            range is < 0 or > byte.MaxValue) return false;

        // Identity is passive captured data. Missing NetId/incarnation and signed PlayerId
        // remain as received; admission to a live resolver is a different contract.
        payload = new Radio(new PlayerIncarnationIdentity(connectionId, netId, playerId, incarnation),
            serial, enabled == 1, (RadioRange)range);
        return true;
    }
}
