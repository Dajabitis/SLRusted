using System.Numerics;
using SLForge.SDK.Events;

namespace SLForge.Host.Game;

// Value boundary only. The future ingress owns the native row stride, pointer,
// extent and guard. These structs deliberately do not declare a wire layout.
internal static class Scp914ItemOutcomePayloads
{
    internal const uint MaxOutputs = 4096;
    private const byte HasPosition = 1;
    private const byte HasAmmoRounds = 2;

    internal readonly record struct RawHeader(ulong Scene, uint Count, int SourceItemType,
        uint SourceNetId, ushort SourceSerial, byte SourceKind, byte SourceWasHeld, byte Setting,
        byte Reserved0 = 0, byte Reserved1 = 0, byte Reserved2 = 0);

    internal readonly record struct RawRow(byte Kind, byte Flags, ushort Serial,
        int ItemType, uint NetId, float X, float Y, float Z, ushort Rounds, ushort Reserved = 0);

    internal readonly record struct Header(ulong Scene, int Count, Scp914ItemSetting Setting,
        Scp914ItemSource Source);

    internal static bool TryHeader(RawHeader raw, out Header header)
    {
        header = default;
        if (raw.Count > MaxOutputs || raw.Setting > (byte)Scp914ItemSetting.VeryFine ||
            raw.Reserved0 != 0 || raw.Reserved1 != 0 || raw.Reserved2 != 0)
            return false;

        Scp914ItemSource source;
        switch ((Scp914ItemSourceKind)raw.SourceKind)
        {
            case Scp914ItemSourceKind.WorldPickup when raw.SourceWasHeld == 0:
                source = new(Scp914ItemSourceKind.WorldPickup, raw.SourceItemType,
                    raw.SourceSerial, raw.SourceNetId, null);
                break;
            case Scp914ItemSourceKind.InventoryItem when raw.SourceNetId == 0 && raw.SourceWasHeld <= 1:
                source = new(Scp914ItemSourceKind.InventoryItem, raw.SourceItemType,
                    raw.SourceSerial, null, raw.SourceWasHeld != 0);
                break;
            default:
                return false;
        }
        header = new(raw.Scene, (int)raw.Count, (Scp914ItemSetting)raw.Setting, source);
        return true;
    }

    internal static bool TryRow(in RawRow raw, out Scp914ItemOutput output)
    {
        output = default;
        if (raw.Reserved != 0) return false;
        switch ((Scp914ItemOutputKind)raw.Kind)
        {
            case Scp914ItemOutputKind.WorldPickup when (raw.Flags & ~(HasPosition | HasAmmoRounds)) == 0:
                // Position and rounds are independently optional. Keep exact copied
                // bits/zero identities; absence ignores unused scalar fields.
                output = new(Scp914ItemOutputKind.WorldPickup, raw.ItemType, raw.Serial, raw.NetId,
                    (raw.Flags & HasPosition) != 0 ? new Vector3(raw.X, raw.Y, raw.Z) : null,
                    (raw.Flags & HasAmmoRounds) != 0 ? raw.Rounds : null, null);
                return true;
            case Scp914ItemOutputKind.InventoryItem when raw.Flags == 0 && raw.NetId == 0 && raw.Rounds == 0:
                output = new(Scp914ItemOutputKind.InventoryItem, raw.ItemType, raw.Serial, null, null, null, null);
                return true;
            case Scp914ItemOutputKind.ReserveAmmo when raw.Flags == 0 && raw.NetId == 0 && raw.Serial == 0:
                output = new(Scp914ItemOutputKind.ReserveAmmo, raw.ItemType, null, null, null, null, raw.Rounds);
                return true;
            default:
                return false;
        }
    }

    // Safe value-only convenience for existing bounded spans. The real ingress
    // can map its generated wire row to TryRow one at a time: no RawRow[] needed.
    // The single temporary decoded array and SDK's defensive copy stay as in Named.
    internal static bool TryCopy(RawHeader raw, ReadOnlySpan<RawRow> rows, out Scp914ItemOutcomeEvent? outcome)
    {
        outcome = null;
        if (!TryHeader(raw, out var header) || rows.Length != header.Count) return false;
        var decoded = new Scp914ItemOutput[header.Count];
        for (int i = 0; i < decoded.Length; i++)
            if (!TryRow(in rows[i], out decoded[i])) return false;
        outcome = new(header.Scene, header.Setting, header.Source, decoded);
        return true;
    }
}
