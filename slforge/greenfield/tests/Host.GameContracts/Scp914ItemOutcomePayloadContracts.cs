using SLForge.Host.Game;
using SLForge.SDK.Events;
using static SLForge.Host.Game.Scp914ItemOutcomePayloads;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    // Cold leaf only; no owner, native pointer, gameplay or test hub registration.
    private static void VerifyScp914ItemOutcomePayloads()
    {
        var world = new RawHeader(ulong.MaxValue, 0, int.MinValue, 0, ushort.MaxValue, 0, 0, 0);
        var inventory = new RawHeader(42, 0, -17, 0, 0, 1, 1, 4);
        Check(TryCopy(world, [], out var empty) && empty is not null &&
            empty.Scene == ulong.MaxValue && empty.Setting == Scp914ItemSetting.Rough &&
            empty.Source == new Scp914ItemSource(Scp914ItemSourceKind.WorldPickup, int.MinValue, ushort.MaxValue, 0, null) &&
            empty.Outputs.Count == 0, "Empty consumption, sparse world source");
        Check(TryHeader(inventory, out var item) &&
            item.Setting == Scp914ItemSetting.VeryFine &&
            item.Source == new Scp914ItemSource(Scp914ItemSourceKind.InventoryItem, -17, 0, null, true),
            "Signed item type, zero serial, held inventory source");
        Check(TryHeader(inventory with { SourceWasHeld = 0 }, out item) && item.Source.WasHeld == false,
            "Unheld inventory source");
        for (byte setting = 0; setting <= 4; setting++)
            Check(TryHeader(world with { Setting = setting }, out var decoded) &&
                (byte)decoded.Setting == setting, "Every known setting is preserved");
        foreach (RawHeader bad in new[]
        {
            world with { Count = MaxOutputs + 1 },
            world with { SourceWasHeld = 1 },
            world with { SourceKind = 2 },
            world with { Setting = 5 },
            world with { Reserved0 = 1 },
            world with { Reserved1 = 1 },
            world with { Reserved2 = 1 },
            inventory with { SourceNetId = 1 },
            inventory with { SourceWasHeld = 2 },
        })
            Check(!TryHeader(bad, out var rejected) && rejected == default, "Malformed outcome header did not reject atomically");

        const int nanBits = unchecked((int)0x7FC01234);
        float negativeZero = BitConverter.Int32BitsToSingle(int.MinValue);
        float nan = BitConverter.Int32BitsToSingle(nanBits);
        RawRow pickup = new(0, 0, 0, int.MinValue, 0, negativeZero, nan, float.PositiveInfinity, 0);
        for (byte flags = 0; flags <= 3; flags++)
        {
            var raw = pickup with { Flags = flags };
            Check(TryRow(in raw, out var output) && output.Kind == Scp914ItemOutputKind.WorldPickup &&
                output.ItemType == int.MinValue && output.Serial == 0 && output.NetId == 0 && output.Rounds is null,
                "World output keeps opaque type, sparse identity and distinct rounds fields");
            Check(output.Position.HasValue == ((flags & 1) != 0) &&
                output.AmmoRounds.HasValue == ((flags & 2) != 0), "Independent position and rounds presence");
            if (output.Position is { } pos)
                Check(BitConverter.SingleToInt32Bits(pos.X) == int.MinValue &&
                    BitConverter.SingleToInt32Bits(pos.Y) == nanBits &&
                    float.IsPositiveInfinity(pos.Z), "Copied coordinates bits, not a new physics constraint");
            if (output.AmmoRounds.HasValue) Check(output.AmmoRounds == 0, "Present zero ammo");
        }

        // Named ignores position when its flags are absent. An inventory row
        // does not acquire bounds on coordinates or a world identity here.
        RawRow kept = new(1, 0, ushort.MaxValue, -2, 0, nan, 7, -3, 0);
        RawRow reserve = new(2, 0, 0, -3, 0, -1, nan, 7, 0);
        Check(TryRow(in kept, out var keptValue) &&
            keptValue == new Scp914ItemOutput(Scp914ItemOutputKind.InventoryItem, -2, ushort.MaxValue, null, null, null, null),
            "Retained item does not materialize unused coordinates");
        Check(TryRow(in reserve, out var reserveValue) &&
            reserveValue == new Scp914ItemOutput(Scp914ItemOutputKind.ReserveAmmo, -3, null, null, null, null, 0),
            "Reserve zero has no serial or world fields");
        foreach (RawRow bad in new[]
        {
            pickup with { Kind = 3 },
            pickup with { Flags = 4 },
            pickup with { Reserved = 1 },
            kept with { Flags = 1 },
            kept with { NetId = 1 },
            kept with { Rounds = 1 },
            reserve with { Flags = 2 },
            reserve with { Serial = 1 },
            reserve with { NetId = 1 },
            reserve with { Reserved = 1 },
        })
            Check(!TryRow(in bad, out var rejected) && rejected == default, "Malformed row did not reject atomically");

        RawRow[] rows = [kept, pickup with { Flags = 2, Rounds = ushort.MaxValue }, reserve];
        Check(TryCopy(inventory with { Count = 3 }, rows, out var copied) && copied is not null &&
            copied.Outputs.Count == 3 && copied.Outputs[0] == keptValue &&
            copied.Outputs[1].Kind == Scp914ItemOutputKind.WorldPickup &&
            copied.Outputs[1].AmmoRounds == ushort.MaxValue && copied.Outputs[1].Position is null &&
            copied.Outputs[2] == reserveValue, "Output order, world counted ammunition and all wire variants");
        rows[0] = default;
        Check(copied!.Outputs[0] == keptValue, "Borrowed row mutation cannot change published value");
        Check(!TryCopy(inventory with { Count = 4 }, rows, out var mismatched) && mismatched is null,
            "Declared count must equal the supplied bounded slice; no silent truncation");

        // Fully backed arrays at the limit and over the limit; check the real
        // out parameter and an invalid last row after thousands of valid rows.
        var maxRows = new RawRow[(int)MaxOutputs];
        Array.Fill(maxRows, kept);
        Check(TryCopy(world with { Count = MaxOutputs }, maxRows, out var max) &&
            max is not null && max.Outputs.Count == (int)MaxOutputs && max.Outputs[^1] == keptValue,
            "Exactly 4096 outputs accepted");
        maxRows[^1] = reserve with { Serial = 1 };
        Check(!TryCopy(world with { Count = MaxOutputs }, maxRows, out var invalidLast) && invalidLast is null,
            "Invalid last row cannot publish any prefix");
        var over = new RawRow[(int)MaxOutputs + 1];
        Array.Fill(over, kept);
        Check(!TryCopy(world with { Count = MaxOutputs + 1 }, over, out var oversized) && oversized is null,
            "Fully backed oversized rows rejected without truncation");
        Console.WriteLine("PASS: cold SCP-914 outcome values, bounded ordered copy and rejection without a prefix");
    }
}
