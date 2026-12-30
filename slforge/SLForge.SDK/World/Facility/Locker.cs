namespace SLForge.SDK.World;

public enum LockerKind { Other, Pedestal, ExperimentalWeapon, RifleRack }

/// <param name="Permissions">All of them are needed. 0 when anybody may open it.</param>
/// <param name="CanInteract">Not while it still opens or closes.</param>
public readonly record struct LockerChamberSnapshot(ushort Permissions, bool IsOpen, bool CanInteract);

public readonly record struct LockerSnapshot(uint NetId, LockerKind Kind, IReadOnlyList<LockerChamberSnapshot> Chambers);

/// <summary>Lockers, racks and pedestals, by their network id. <see cref="Physics.TryAim"/> finds them.</summary>
public static class Lockers
{
    public static bool TryRead(uint netId, out LockerSnapshot locker) => SlForgeGame.TryLocker(netId, out locker);
    public static bool TrySetOpen(uint netId, byte chamber, bool open) => SlForgeGame.SetLockerOpen(netId, chamber, open);
    /// <summary>The sound and the lights of a card that does not fit.</summary>
    /// <param name="permissions">Those that the player has.</param>
    public static bool TryPlayDenied(uint netId, byte chamber, ushort permissions = 0) => SlForgeGame.DenyLocker(netId, chamber, permissions);
}
