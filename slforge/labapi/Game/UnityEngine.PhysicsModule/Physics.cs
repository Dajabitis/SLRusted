extern alias sdk;
using SdkAim = sdk::SLForge.SDK.World.AimHit;
using SdkPhysics = sdk::SLForge.SDK.World.Physics;

namespace UnityEngine;

public enum QueryTriggerInteraction { UseGlobal, Ignore, Collide }

public struct RaycastHit
{
    public Vector3 point { get; set; }
    public Vector3 normal { get; set; }
    public float distance { get; set; }

    internal SdkAim? Aim { get; init; }

    /// <summary>What was hit. The same thing always has the same object.</summary>
    public readonly Transform? transform => Aim is { } aim ? Physics.ObjectOf?.Invoke(aim).transform : null;
}

public static class Physics
{
    /// <summary>Finds the object of what a ray has met.</summary>
    internal static Func<SdkAim, GameObject>? ObjectOf;

    public static bool Raycast(Vector3 origin, Vector3 direction, out RaycastHit hitInfo, float maxDistance, int layerMask) =>
        Raycast(origin, direction, out hitInfo, maxDistance, layerMask, QueryTriggerInteraction.UseGlobal);

    /// <summary>Meets the map, pickups and grenades, never players.</summary>
    public static bool Raycast(Vector3 origin, Vector3 direction, out RaycastHit hitInfo, float maxDistance, int layerMask, QueryTriggerInteraction queryTriggerInteraction)
    {
        hitInfo = default;
        if (!SdkPhysics.TryAim(new(origin.x, origin.y, origin.z), new(direction.x, direction.y, direction.z), maxDistance, out var hit, unchecked((uint)layerMask)))
            return false;
        hitInfo = new RaycastHit
        {
            point = new(hit.Point.X, hit.Point.Y, hit.Point.Z),
            normal = new(hit.Normal.X, hit.Normal.Y, hit.Normal.Z),
            distance = hit.Distance,
            Aim = hit,
        };
        return true;
    }

    public static bool Linecast(Vector3 start, Vector3 end, int layerMask, QueryTriggerInteraction queryTriggerInteraction) =>
        Linecast(start, end, out _, layerMask, queryTriggerInteraction);

    /// <summary>As <see cref="Raycast(Vector3, Vector3, out RaycastHit, float, int)"/>.</summary>
    public static bool Linecast(Vector3 start, Vector3 end, out RaycastHit hitInfo, int layerMask, QueryTriggerInteraction queryTriggerInteraction)
    {
        hitInfo = default;
        Vector3 way = end - start;
        return way.sqrMagnitude > 0 && Raycast(start, way, out hitInfo, way.magnitude, layerMask, queryTriggerInteraction);
    }

    /// <summary>Asks the server whether a capsule touches the map.</summary>
    internal static Func<Vector3, Vector3, float, int, bool, bool>? TouchesCapsule;

    /// <summary>Meets the map, never pickups or players. Triggers count unless they are to be ignored, as in Unity.</summary>
    public static bool CheckCapsule(Vector3 start, Vector3 end, float radius, int layermask, QueryTriggerInteraction queryTriggerInteraction) =>
        TouchesCapsule?.Invoke(start, end, radius, layermask, queryTriggerInteraction != QueryTriggerInteraction.Ignore) == true;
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

    /// <summary>For one physics step.</summary>
    void AddForce(Vector3 force) => Velocity += force * (Time.fixedDeltaTime / Mathf.Max(Mass, LightestMass));

    /// <summary>The server wakes what is given a speed.</summary>
    void Wake() => Velocity = Velocity;

    /// <summary><c>PickupStandardPhysics.MinWeight</c>.</summary>
    const float LightestMass = 0.001f;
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
    /// <summary>The server never holds one still.</summary>
    public bool isKinematic => false;
    public void WakeUp() => _body.Wake();

    public void AddForce(Vector3 force) => AddForce(force, ForceMode.Force);

    /// <summary>A push at once. <see cref="ForceMode.Force"/> and <see cref="ForceMode.Acceleration"/> count for one physics step.</summary>
    public void AddForce(Vector3 force, ForceMode mode)
    {
        switch (mode)
        {
            case ForceMode.Force: _body.AddForce(force); break;
            case ForceMode.Impulse: _body.AddForce(force / Time.fixedDeltaTime); break;
            case ForceMode.Acceleration: linearVelocity += force * Time.fixedDeltaTime; break;
            default: linearVelocity += force; break;
        }
    }
}
