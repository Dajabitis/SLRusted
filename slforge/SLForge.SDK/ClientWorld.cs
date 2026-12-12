using System.Numerics;
namespace SLForge.SDK;

/// <summary>Experimental visual-only primitive. Round-scoped; not a Unity object or a physics body.
/// Disconnection/scene replacement retires it. Explicitly destroy it before plugin unload.
/// No automatic per-plugin ownership, visibility groups or persistent reconnect restoration yet.</summary>
public readonly struct ClientVisual
{
    private readonly PrivateVisualNativeV1 id;
    internal ClientVisual(PrivateVisualNativeV1 value) => id=value;
    public uint NetId => id.NetId;
    public ulong WorldId => id.WorldId;
    public bool TryUpdate(ObjectPose pose,Vector4 color) => SlForgeGame.UpdatePrivatePrimitive(id,pose,color);
    public bool TryDestroy() => SlForgeGame.DestroyPrivatePrimitive(id);
}

public readonly struct ClientWorld
{
    private readonly EntityHandle player;
    internal ClientWorld(EntityHandle player) => this.player=player;
    public bool TrySpawnPrimitive(PrimitiveShape shape,ObjectPose pose,Vector4 color,out ClientVisual visual)
        => SlForgeGame.SpawnPrivatePrimitive(player,new(shape,pose,color,PrimitiveFlags.Visible),out visual);
}
