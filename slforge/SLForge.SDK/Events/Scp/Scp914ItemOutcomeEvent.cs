using System.Numerics;

namespace SLForge.SDK.Events;

public enum Scp914ItemSetting : byte { Rough, Coarse, OneToOne, Fine, VeryFine }
public enum Scp914ItemSourceKind : byte { WorldPickup, InventoryItem }
public enum Scp914ItemOutputKind : byte { WorldPickup, InventoryItem, ReserveAmmo }

/// <summary>Copied identity of the converted item; not a current item or player handle.</summary>
public readonly record struct Scp914ItemSource(
    Scp914ItemSourceKind Kind, int ItemType, ushort Serial, uint? NetId, bool? WasHeld);

/// <summary>One committed result. Position and ammo counts are populated only when reported for
/// that result kind. A reserve ammo row uses Rounds and has no item serial.</summary>
public readonly record struct Scp914ItemOutput(
    Scp914ItemOutputKind Kind, int ItemType, ushort? Serial, uint? NetId,
    Vector3? Position, ushort? AmmoRounds, ushort? Rounds);

/// <summary>Committed conversion of one item in this scene. Zero outputs means consumption without
/// replacement. Outputs preserve native order and contain no live entity handles.</summary>
public sealed class Scp914ItemOutcomeEvent
{
    public ulong Scene { get; }
    public Scp914ItemSetting Setting { get; }
    public Scp914ItemSource Source { get; }
    public IReadOnlyList<Scp914ItemOutput> Outputs { get; }

    internal Scp914ItemOutcomeEvent(ulong scene, Scp914ItemSetting setting, Scp914ItemSource source,
        ReadOnlySpan<Scp914ItemOutput> outputs)
    {
        Scene = scene;
        Setting = setting;
        Source = source;
        Outputs = Array.AsReadOnly(outputs.ToArray());
    }
}
