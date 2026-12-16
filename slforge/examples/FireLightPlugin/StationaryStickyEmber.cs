using System.Numerics;
using SLForge.SDK.World;

namespace SlForge.Examples.FireLight;

/// <summary>Source-only cosmetic pilot: one fixed, visible sphere and a bounded owner-scene lifetime.</summary>
public sealed class StationaryStickyEmber : Component
{
    const float LifetimeSeconds = 10f;
    static readonly Vector4 Color = new(1f, 0.4f, 0f, 0.7f);
    ObjectPose initial;
    AdminToy visual;
    float elapsed;

    /// <summary>Place from a live owner callback. Drive this scene with SceneObject.Advance.</summary>
    public static SceneObject Place(Vector3 position)
    {
        var scene = SceneObject.Create("Stationary sticky ember");
        try
        {
            scene.Transform.Position = position;
            scene.AddComponent<StationaryStickyEmber>();
            return scene;
        }
        catch
        {
            scene.Destroy();
            throw;
        }
    }

    protected override bool ReceivesUpdates => true;

    protected override void OnEnable()
    {
        elapsed = 0f;
        initial = new(Transform.Position, Quaternion.Identity, new Vector3(0.2f));
        visual = AdminToys.SpawnPrimitive(new(PrimitiveShape.Sphere, initial, Color, PrimitiveFlags.Visible));
    }

    protected override void OnUpdate(float deltaSeconds)
    {
        elapsed += deltaSeconds;
        if (elapsed >= LifetimeSeconds)
        {
            Object.Destroy();
            return;
        }

        // Match the source size curve's 0.25 start after the first callback.
        // Never submit a zero-size native transform; retire at the deadline.
        float scale = MathF.Max(0.001f, 0.25f * (1f - elapsed / LifetimeSeconds));
        if (!visual.TrySetTransform(initial with { Scale = new Vector3(scale) }))
            Object.Destroy(); // Removed externally: never spawn a replacement from the update.
    }

    protected override void OnDisable() => Release();
    protected override void OnDestroy() => Release();

    void Release()
    {
        var owned = visual;
        visual = default;
        if (owned.IsAssigned) _ = owned.TryDestroy();
    }
}
