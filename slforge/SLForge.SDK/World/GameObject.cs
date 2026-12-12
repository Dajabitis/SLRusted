namespace SLForge.SDK.World;

/// <summary>Handle to an authoritative network object; not a Unity GameObject.</summary>
public readonly struct GameObject(EntityHandle handle) : IEquatable<GameObject>
{
    public EntityHandle Handle { get; } = handle;
    public uint NetId => Handle.Id;
    public bool Exists => SlForgeGame.ObjectExists(Handle);

    public static GameObject Get(uint netId) => GameObjects.Get(netId);
    public static bool TryGet(uint netId, out GameObject obj) => GameObjects.TryGet(netId, out obj);

    public bool Equals(GameObject other) => Handle.Equals(other.Handle);
    public override bool Equals(object? obj) => obj is GameObject other && Equals(other);
    public override int GetHashCode() => Handle.GetHashCode();
    public static bool operator ==(GameObject left, GameObject right) => left.Equals(right);
    public static bool operator !=(GameObject left, GameObject right) => !left.Equals(right);
    public override string ToString() => $"GameObject {Handle}";
}

public static class GameObjects
{
    public static bool TryGet(uint netId, out GameObject obj) => SlForgeGame.TryGetObject(netId, out obj);
    public static GameObject Get(uint netId) => TryGet(netId, out var obj)
        ? obj : throw new GameEntityUnavailableException($"Network object {netId} is unavailable");
}
