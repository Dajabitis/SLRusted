using UnityEngine;

namespace LabApi.Features.Wrappers;

// What ties Unity's objects to those of the server.

internal sealed class PlayerPlace(Player player) : IPlace
{
    public uint Id => player.NetworkId;
    public string Name => "Player";
    public bool Exists => !player.IsDestroyed;
    public Vector3 Position { get => player.Position; set => player.Position = value; }
    /// <summary>Players turn themselves.</summary>
    public Quaternion Rotation { get => player.Rotation; set { } }
    public Vector3 Scale { get => player.Scale; set => player.Scale = value; }
}

internal sealed class PickupPlace(Pickup pickup) : IPlace
{
    public uint Id => pickup.Base.netId;
    public string Name => $"{pickup.Type}(Clone)";
    public bool Exists => !pickup.IsDestroyed;
    public Vector3 Position { get => pickup.Position; set => pickup.Position = value; }
    public Quaternion Rotation { get => pickup.Rotation; set => pickup.Rotation = value; }
    public Vector3 Scale { get => pickup.Size; set => throw new NotSupportedException("A pickup keeps the size it was made with"); }
    public void Destroy() => pickup.Destroy();
    public void Fill(GameObject owner)
    {
        foreach (Component? part in new Component?[] { pickup.Base, pickup.Rigidbody })
            if (part is { Owner: null })
                owner.Attach(part);
    }
}

/// <summary>For rooms and doors, which stay where the map has them.</summary>
internal sealed class FixedPlace(uint id, string name, Vector3 position, Quaternion rotation, Func<bool> exists) : IPlace
{
    public uint Id => id;
    public string Name => name;
    public bool Exists => exists();
    public Vector3 Position { get => position; set => throw Stays(); }
    public Quaternion Rotation { get => rotation; set => throw Stays(); }
    public Vector3 Scale { get => Vector3.one; set => throw Stays(); }

    private NotSupportedException Stays() => new($"{name} is a part of the map and cannot be moved");
}
