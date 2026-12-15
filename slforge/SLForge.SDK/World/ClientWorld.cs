using System.Numerics;
namespace SLForge.SDK.World;

/// <summary>
/// Experimental visual-only primitive shown to one player. Identity is the host-issued
/// round-local visual ID plus the recipient player generation; it is not a network
/// object handle and cannot be verified without a host call, so destroying it twice
/// simply reports false the second time. Round-scoped; not a Unity object or a physics
/// body. Disconnection/scene replacement retires it. Spawns during a plugin callback
/// are tracked and destroyed on unload; spawns outside one stay manual. No visibility
/// groups or persistent reconnect restoration.
/// </summary>
public readonly struct ClientVisual : IEquatable<ClientVisual>
{
    private readonly PrivateVisualNative id;
    public EntityHandle Owner { get; }
    internal ClientVisual(PrivateVisualNative value, EntityHandle owner)
    {
        id = value;
        Owner = owner;
    }
    public uint NetId => id.NetId;
    public ulong WorldId => id.WorldId;
    public bool IsAssigned => id.WorldId != 0 || id.NetId != 0;
    public bool TryUpdate(ObjectPose pose, Vector4 color) => SlForgeGame.UpdatePrivatePrimitive(id, pose, color);
    public bool TryDestroy() => SlForgeGame.DestroyPrivatePrimitive(id);

    // Identity is (owner generation, world, visual id). RecipientNetId is a host
    // routing detail already implied by Owner, so it stays out of equality.
    public bool Equals(ClientVisual other) => Owner.Equals(other.Owner) &&
        id.WorldId == other.id.WorldId && id.NetId == other.id.NetId;
    public override bool Equals(object? obj) => obj is ClientVisual other && Equals(other);
    public override int GetHashCode() => HashCode.Combine(Owner, id.WorldId, id.NetId);
    public static bool operator ==(ClientVisual left, ClientVisual right) => left.Equals(right);
    public static bool operator !=(ClientVisual left, ClientVisual right) => !left.Equals(right);
    public override string ToString() => $"ClientVisual {NetId} for player {Owner}";
}

public readonly struct ClientWorld
{
    private readonly EntityHandle player;
    internal ClientWorld(EntityHandle player) => this.player = player;
    /// <summary>Whether this host installed the optional point-light table, not a phase permit.</summary>
    public static bool SupportsPrivatePointLights => SlForgeGame.HasPrivatePointLightApiV1;

    /// <summary>Spawn for this ready recipient only. False on unsupported host or unavailable scope/recipient.
    /// No public light, collider or substitute is created. Call in the owner-command phase.</summary>
    public bool TrySpawnPointLight(PointLightSettings settings, out ClientPointLight light) =>
        SlForgeGame.TrySpawnPrivatePointLight(player, settings, out light);

    public bool TrySpawnPrimitive(PrimitiveShape shape, ObjectPose pose, Vector4 color, out ClientVisual visual)
        => SlForgeGame.SpawnPrivatePrimitive(player, new(shape, pose, color, PrimitiveFlags.Visible), out visual);
}
