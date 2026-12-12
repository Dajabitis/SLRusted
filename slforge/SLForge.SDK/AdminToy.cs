using System.Numerics;

namespace SLForge.SDK;

/// <summary>Observation of a real server toy, not a per-client object or an owned plugin resource.</summary>
public readonly record struct AdminToySnapshot(EntityHandle Handle, Vector3 Position, Quaternion Rotation, Vector3 Scale)
{
    public uint NetId => Handle.Id;
    internal static AdminToySnapshot From(ToyStateNativeV1 raw) => new(raw.Handle,
        new(raw.PositionX, raw.PositionY, raw.PositionZ), new(raw.RotationX, raw.RotationY, raw.RotationZ, raw.RotationW),
        new(raw.ScaleX, raw.ScaleY, raw.ScaleZ));
}

public static class AdminToys
{
    public static IReadOnlyList<AdminToySnapshot> List => SlForgeGame.ReadToys();
    public static bool TrySpawnPrimitive(PrimitiveSettings settings,out GameObject obj) => SlForgeGame.SpawnPrimitive(settings,out obj);
    public static bool TryTransform(GameObject toy,ObjectPose pose) => SlForgeGame.TransformToy(toy.Handle,pose);
    public static bool TryDestroy(GameObject toy) => SlForgeGame.DestroyToy(toy.Handle);
    public static bool TrySetPrimitiveColor(GameObject toy,Vector4 color) => SlForgeGame.ColorToy(toy.Handle,color);
    public static bool TrySetText(GameObject toy,string text) => SlForgeGame.TextToy(toy.Handle,text);
}
