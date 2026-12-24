extern alias sdk;
using InventorySystem.Items;
using InventorySystem.Items.Usables.Scp244;
using UnityEngine;
using SdkItemType = sdk::SLForge.SDK.Features.Items.ItemTypeId;
using SdkMap = sdk::SLForge.SDK.World.Map;
using SdkPickup = sdk::SLForge.SDK.Features.Items.Pickup;

namespace LabApi.Features.Wrappers;

/// <summary>An item in the world that a plugin has made.</summary>
public class Pickup
{
    private readonly Quaternion _rotation;
    private SdkPickup? _pickup;

    internal Pickup(ItemType type, Vector3 position, Quaternion rotation = default) => (Type, Position, _rotation) = (type, position, rotation);

    public ItemType Type { get; }
    public Vector3 Position { get; }
    public ushort Serial => _pickup?.Snapshot.Serial ?? 0;
    public bool IsDestroyed => _pickup is { } pickup && !pickup.TryRefresh(out _);

    /// <summary>Always null: the server moves its pickups itself.</summary>
    public Rigidbody? Rigidbody => null;

    // An unset rotation is all zeros.
    private System.Numerics.Quaternion? Turned =>
        _rotation is { x: 0, y: 0, z: 0, w: 0 } ? null : new(_rotation.x, _rotation.y, _rotation.z, _rotation.w);

    public static Pickup? Create(ItemType type, Vector3 position) => Create(type, position, default, Vector3.one);
    public static Pickup? Create(ItemType type, Vector3 position, Quaternion rotation) => Create(type, position, rotation, Vector3.one);
    public static Pickup? Create(ItemType type, Vector3 position, Quaternion rotation, Vector3 scale) => Create(type, position, rotation, scale, true);

    /// <summary>The scale has to be one.</summary>
    public static Pickup? Create(ItemType type, Vector3 position, Quaternion rotation, Vector3 scale, bool networkSpawn = true)
    {
        if (type == ItemType.None)
            return null;
        if (scale != Vector3.one)
            throw new NotSupportedException("Pickups cannot be scaled yet");
        Pickup pickup = type is ItemType.SCP244a or ItemType.SCP244b ? new Scp244Pickup(type, position) : new Pickup(type, position, rotation);
        if (networkSpawn)
            pickup.Spawn();
        return pickup;
    }

    public virtual void Spawn()
    {
        if (_pickup is null && SdkMap.TrySpawnPickup((SdkItemType)Type, new(Position.x, Position.y, Position.z), out SdkPickup pickup, Turned))
            _pickup = pickup;
    }
}

public class Scp244Pickup : Pickup
{
    private bool _isSpawned;

    internal Scp244Pickup(ItemType type, Vector3 position) : base(type, position) { }

    /// <summary>Has to be set before <see cref="Spawn"/>.</summary>
    public Scp244State State
    {
        get;
        set
        {
            if (_isSpawned)
                throw new NotSupportedException("SCP-244 cannot be changed once it is there");
            field = value;
        }
    }

    public override void Spawn()
    {
        if (_isSpawned)
            return;
        _isSpawned = true;
        if (State == Scp244State.Active)
            SdkMap.TrySpawnVase((SdkItemType)Type, new(Position.x, Position.y, Position.z));
        else
            base.Spawn();
    }
}

public class Projectile : Pickup { internal Projectile(ItemType type, Vector3 position) : base(type, position) { } }

public class TimedGrenadeProjectile : Projectile
{
    private TimedGrenadeProjectile(ItemType type, Vector3 position) : base(type, position) { }

    /// <summary>A frag or flash grenade. It needs an owner; the server knows none without.</summary>
    public static TimedGrenadeProjectile? SpawnActive(Vector3 pos, ItemType type, Player? owner = null, double timeOverride = -1d) =>
        owner is not null && SdkMap.TrySpawnGrenade((SdkItemType)type, new(pos.x, pos.y, pos.z), owner.Sdk, (float)timeOverride)
            ? new TimedGrenadeProjectile(type, pos)
            : null;
}

public class Hazard { internal Hazard() { } }
public class DecayableHazard : Hazard { internal DecayableHazard() { } }

/// <summary>The puddle of SCP-173. It always lies flat and has its own size.</summary>
public class TantrumHazard : DecayableHazard
{
    private TantrumHazard() { }

    public static TantrumHazard? Create(Vector3 position, bool networkSpawn = true) => Create(position, default, Vector3.one, networkSpawn);
    public static TantrumHazard? Create(Vector3 position, Quaternion rotation, bool networkSpawn = true) => Create(position, rotation, Vector3.one, networkSpawn);
    public static TantrumHazard? Create(Vector3 position, Quaternion rotation, Vector3 scale, bool networkSpawn = true) =>
        SdkMap.TrySpawnTantrum(new(position.x, position.y, position.z)) ? new TantrumHazard() : null;
}
