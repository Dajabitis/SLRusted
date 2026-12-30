using System.Numerics;

namespace SLForge.SDK.World;

/// <summary>What a ray has met.</summary>
public enum AimTarget
{
    Map,
    /// <summary>The leaf of a door. The part is the index of its component.</summary>
    Door,
    DoorButton,
    /// <summary>The part is the <see cref="ElevatorGroup"/>.</summary>
    ElevatorPanel,
    /// <summary>The part is the chamber, or -1.</summary>
    Locker,
    /// <summary>The panel in the silo. The part is the button, or -1.</summary>
    WarheadLever,
    /// <summary>The panel on the surface.</summary>
    WarheadStart,
    /// <summary>The part is the item type, also for <see cref="Projectile"/>.</summary>
    Pickup,
    Projectile,
}

/// <param name="Name">The name of the object, as the game has it.</param>
public readonly record struct AimHit(AimTarget Target, uint NetId, int Part, string Name, Vector3 Point, Vector3 Normal,
    float Distance, int Layer, uint Group);
