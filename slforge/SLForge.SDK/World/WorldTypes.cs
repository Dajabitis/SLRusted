using System.Numerics;
namespace SLForge.SDK.World;

public readonly record struct ObjectPose(Vector3 Position, Quaternion Rotation, Vector3 Scale)
{
    public static ObjectPose At(Vector3 position) => new(position,Quaternion.Identity,Vector3.One);
}

// Only the six primitives implemented by this Rust core. New 15.0 shapes require native support.
public enum PrimitiveShape { Sphere=0, Capsule=1, Cylinder=2, Cube=3, Plane=4, Quad=5 }
[Flags]
public enum PrimitiveFlags : uint { None=0, Collidable=1, Visible=2 }
public readonly record struct PrimitiveSettings(PrimitiveShape Shape,ObjectPose Pose,Vector4 Color,PrimitiveFlags Flags);

[Flags]
public enum DoorLockReason : uint
{
    None=0, Regular079=1, Lockdown079=2, Warhead=4, AdminCommand=8, DecontLockdown=16,
    DecontEvacuate=32, SpecialDoorFeature=64, NoPower=128, Isolation=256, Lockdown2176=512
}
public readonly record struct DoorAnimationSnapshot(float Progress,float ExactState,bool CollidersTrigger);

/// <summary><c>Broadcast.BroadcastFlags</c> values as sent to clients.</summary>
public enum BroadcastFlags : uint
{
    Normal = 0,
    Truncated = 1,
    AdminChat = 2,
}
