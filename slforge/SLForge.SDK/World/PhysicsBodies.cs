using System.Numerics;

namespace SLForge.SDK.World;

/// <summary>
/// Spawning primitive toys with collision. These are replicated admin toys: with
/// <see cref="PrimitiveFlags.Collidable"/> only, the client hides the renderer but the
/// object still replicates (the physics-only *visual* mode). A collider with no
/// replicated object at all exists in the Rust SDK; the C# form awaits dedicated
/// ABI slots. Spawns during a plugin callback are tracked and destroyed on unload.
/// </summary>
public static class PhysicsBodies
{
    public static bool TryCreatePrimitive(PrimitiveShape shape, ObjectPose pose, PrimitiveFlags flags, out AdminToy body, Vector4 color = default) =>
        AdminToys.TrySpawnPrimitive(new PrimitiveSettings(shape, pose, color, flags), out body);

    public static AdminToy CreatePrimitive(PrimitiveShape shape, ObjectPose pose, PrimitiveFlags flags, Vector4 color = default) =>
        TryCreatePrimitive(shape, pose, flags, out var body, color) ? body
        : throw new GameEntityUnavailableException("Primitive body could not be spawned");

    /// <summary>Creates a box body of the given full <paramref name="size"/> extents.</summary>
    public static bool TryCreateBox(Vector3 position, Quaternion rotation, Vector3 size, out AdminToy body,
        PrimitiveFlags flags = PrimitiveFlags.Collidable | PrimitiveFlags.Visible) =>
        TryCreatePrimitive(PrimitiveShape.Cube, new ObjectPose(position, rotation, size), flags, out body);

    public static AdminToy CreateBox(Vector3 position, Quaternion rotation, Vector3 size,
        PrimitiveFlags flags = PrimitiveFlags.Collidable | PrimitiveFlags.Visible) =>
        TryCreateBox(position, rotation, size, out var body, flags) ? body
        : throw new GameEntityUnavailableException("Box body could not be spawned");

    public static bool TryCreateSphere(Vector3 position, Quaternion rotation, Vector3 size, out AdminToy body,
        PrimitiveFlags flags = PrimitiveFlags.Collidable | PrimitiveFlags.Visible) =>
        TryCreatePrimitive(PrimitiveShape.Sphere, new ObjectPose(position, rotation, size), flags, out body);

    public static AdminToy CreateSphere(Vector3 position, Quaternion rotation, Vector3 size,
        PrimitiveFlags flags = PrimitiveFlags.Collidable | PrimitiveFlags.Visible) =>
        TryCreateSphere(position, rotation, size, out var body, flags) ? body
        : throw new GameEntityUnavailableException("Sphere body could not be spawned");

    public static bool TryCreateCapsule(Vector3 position, Quaternion rotation, Vector3 size, out AdminToy body,
        PrimitiveFlags flags = PrimitiveFlags.Collidable | PrimitiveFlags.Visible) =>
        TryCreatePrimitive(PrimitiveShape.Capsule, new ObjectPose(position, rotation, size), flags, out body);

    public static AdminToy CreateCapsule(Vector3 position, Quaternion rotation, Vector3 size,
        PrimitiveFlags flags = PrimitiveFlags.Collidable | PrimitiveFlags.Visible) =>
        TryCreateCapsule(position, rotation, size, out var body, flags) ? body
        : throw new GameEntityUnavailableException("Capsule body could not be spawned");

    /// <summary>Spawns many primitive bodies in one call; failures are skipped.</summary>
    public static IReadOnlyList<AdminToy> CreatePrimitivesBatch(IEnumerable<PrimitiveSettings> specs)
    {
        var created = new List<AdminToy>();
        foreach (var spec in specs)
        {
            if (AdminToys.TrySpawnPrimitive(spec, out var body))
                created.Add(body);
        }
        return created;
    }

    /// <summary>Destroys many primitive bodies; returns how many were removed.</summary>
    public static int DestroyBatch(IEnumerable<AdminToy> bodies)
    {
        var removed = 0;
        foreach (var body in bodies)
        {
            if (body.TryDestroy()) removed++;
        }
        return removed;
    }
}
