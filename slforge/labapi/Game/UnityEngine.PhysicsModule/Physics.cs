extern alias sdk;
using SdkPhysics = sdk::SLForge.SDK.World.Physics;

namespace UnityEngine;

public enum QueryTriggerInteraction { UseGlobal, Ignore, Collide }

public struct RaycastHit
{
    public Vector3 point { get; set; }
    public Vector3 normal { get; set; }
    public float distance { get; set; }
}

public static class Physics
{
    /// <summary>Meets the map only, never players or pickups.</summary>
    public static bool Raycast(Vector3 origin, Vector3 direction, out RaycastHit hitInfo, float maxDistance, int layerMask, QueryTriggerInteraction queryTriggerInteraction)
    {
        hitInfo = default;
        if (!SdkPhysics.TryRaycast(new(origin.x, origin.y, origin.z), new(direction.x, direction.y, direction.z), maxDistance, out var hit, unchecked((uint)layerMask)))
            return false;
        hitInfo = new RaycastHit
        {
            point = new(hit.Point.X, hit.Point.Y, hit.Point.Z),
            normal = new(hit.Normal.X, hit.Normal.Y, hit.Normal.Z),
            distance = hit.Distance,
        };
        return true;
    }
}

/// <summary>Never handed out: the server moves its pickups itself.</summary>
public class Rigidbody : Component
{
    internal Rigidbody() { }
    public Vector3 velocity { get; set; }
    public Vector3 angularVelocity { get; set; }
}
