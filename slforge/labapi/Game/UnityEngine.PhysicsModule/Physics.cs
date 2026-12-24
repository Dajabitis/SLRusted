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

public enum ForceMode { Force, Impulse, VelocityChange, Acceleration = 5 }

/// <summary>What a <see cref="Rigidbody"/> stands for.</summary>
internal interface IBody
{
    Vector3 Position { get; set; }
    Quaternion Rotation { get; set; }
    Vector3 Velocity { get; set; }
    Vector3 AngularVelocity { get; set; }
    float Mass { get; }
}

/// <summary>The body of a pickup. The server moves it; plugins can place and push it.</summary>
public class Rigidbody : Component
{
    private readonly IBody _body;

    internal Rigidbody(IBody body) => _body = body;

    public Vector3 linearVelocity { get => _body.Velocity; set => _body.Velocity = value; }
    public Vector3 velocity { get => linearVelocity; set => linearVelocity = value; }
    public Vector3 angularVelocity { get => _body.AngularVelocity; set => _body.AngularVelocity = value; }
    public Vector3 position { get => _body.Position; set => _body.Position = value; }
    public Quaternion rotation { get => _body.Rotation; set => _body.Rotation = value; }
    public float mass => _body.Mass;

    public void AddForce(Vector3 force) => AddForce(force, ForceMode.Force);

    /// <summary>Only a push at once: <see cref="ForceMode.Impulse"/> or <see cref="ForceMode.VelocityChange"/>.</summary>
    public void AddForce(Vector3 force, ForceMode mode) => linearVelocity += mode switch
    {
        ForceMode.VelocityChange => force,
        ForceMode.Impulse => force / Mathf.Max(mass, LightestMass),
        _ => throw new NotSupportedException($"Pickups cannot be pushed with {mode} yet"),
    };

    /// <summary><c>PickupStandardPhysics.MinWeight</c>.</summary>
    private const float LightestMass = 0.001f;
}
