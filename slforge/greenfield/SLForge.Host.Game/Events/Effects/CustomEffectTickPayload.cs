using System.Text;
using SLForge.Greenfield.Wire;
using SLForge.SDK.Events;

namespace SLForge.Host.Game;

/// <summary>Value-only validation/materialization for a committed effect tick.</summary>
internal readonly record struct CustomEffectTickPayload(PlayerIncarnationIdentity Actor,
    ulong InstanceGeneration, float Intensity, float Remaining, string TypeId)
{
    internal const uint MaxTypeBytes = 128;
    private static readonly UTF8Encoding StrictUtf8 = new(false, true);

    // Independent of live resolution: sparse identity must stay exactly as reported.
    // Header and byte extent are intentionally separate from UTF-8 materialization.
    internal static bool ValidHeader(in CustomEffectPostV1 row) =>
        row.ConnectionId >= 0 && row.InstanceGeneration != 0 && row.Reserved == 0 &&
        row.Cause == 0 && row.TypeBytes is >= 1 and <= MaxTypeBytes &&
        float.IsFinite(row.Intensity) && float.IsFinite(row.Remaining) && row.Remaining >= 0;

    internal static bool TryCopy(in CustomEffectPostV1 row, ReadOnlySpan<byte> type,
        out CustomEffectTickPayload payload)
    {
        payload = default;
        if (!ValidHeader(in row) || type.Length != (int)row.TypeBytes) return false;
        string owned;
        try { owned = StrictUtf8.GetString(type); }
        catch (DecoderFallbackException) { return false; }
        payload = new(new PlayerIncarnationIdentity(row.ConnectionId, row.NetId, row.PlayerId, row.Incarnation),
            row.InstanceGeneration, row.Intensity, row.Remaining, owned);
        return true;
    }

    // Strict validation without creating a string for an installed idle roster.
    internal static bool IsValidUtf8(ReadOnlySpan<byte> type)
    {
        try { _ = StrictUtf8.GetCharCount(type); return true; }
        catch (DecoderFallbackException) { return false; }
    }

    internal CustomEffectTickedEvent ToEvent() => new(Actor.ConnectionId, Actor.NetId, Actor.PlayerId,
        Actor.Incarnation, TypeId, InstanceGeneration, Intensity, Remaining);
}
