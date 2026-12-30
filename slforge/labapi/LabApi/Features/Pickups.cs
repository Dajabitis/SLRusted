extern alias sdk;
using System.Diagnostics.CodeAnalysis;
using InventorySystem.Items;
using InventorySystem.Items.Pickups;
using InventorySystem.Items.ThrowableProjectiles;
using InventorySystem.Items.Usables.Scp244;
using UnityEngine;
using SdkItemType = sdk::SLForge.SDK.Features.Items.ItemTypeId;
using SdkMap = sdk::SLForge.SDK.World.Map;
using BaseJailbirdPickup = InventorySystem.Items.Jailbird.JailbirdPickup;
using SdkPickup = sdk::SLForge.SDK.Features.Items.Pickup;
using SdkPickups = sdk::SLForge.SDK.Features.Items.Pickups;

namespace LabApi.Features.Wrappers;

/// <summary>An item in the world. The same pickup is always the same object.</summary>
public class Pickup
{
    private static readonly Dictionary<uint, Pickup> Known = [];
    private static Dictionary<uint, SdkPickup> _listed = [];
    private static int _listedAt = -1;

    /// <summary>What a plugin has asked for before the pickup was there.</summary>
    private readonly List<Action<SdkPickup>> _afterSpawn = [];
    private readonly ushort _serial;
    private SdkPickup? _pickup;
    private Vector3 _position;
    private Quaternion _rotation;
    private Vector3 _scale = Vector3.one;
    private int _readAt = -1;
    private bool _isDestroyed;

    internal Pickup(ItemType type, Vector3 position, Quaternion rotation = default)
    {
        (Type, _position, _rotation) = (type, position, rotation);
        Base.Real = new PickupPlace(this);
    }

    /// <summary>One the server tells about.</summary>
    internal Pickup(ItemType type, ushort serial, Vector3 position, ItemPickupBase pickup) : this(type, position)
    {
        (_serial, Base) = (serial, pickup);
        Base.Real = new PickupPlace(this);
        Base.Info = new(type, 0, serial);
        Base.PhysicsModule ??= new PickupStandardPhysics(Base, Rigidbody!);
        Base.InfoChanged = info =>
        {
            if (info.ItemId != Type)
                throw new NotSupportedException("A pickup cannot become another item");
            IsLocked = info.Locked;
            if (info.WeightKg > 0)
                Weight = info.WeightKg;
        };
    }

    internal static Pickup Of(ItemType type, ushort serial, uint netId, Vector3 position, int charges)
    {
        if (netId != 0 && Known.TryGetValue(netId, out Pickup? known) && known.Type == type && known.Serial == serial)
        {
            if (known.Base is BaseJailbirdPickup jailbird)
                jailbird.TotalCharges = charges;
            return known;
        }
        ItemPickupBase whole = BaseOf(type);
        whole.netId = netId;
        if (whole is BaseJailbirdPickup used)
            used.TotalCharges = charges;
        Pickup pickup = Make(type, serial, position, whole);
        if (netId != 0)
            Known[netId] = pickup;
        return pickup;
    }

    private static Pickup Of(SdkPickup pickup)
    {
        Pickup found = Of((ItemType)pickup.Type, pickup.Serial, pickup.NetId, From(pickup.Position), 0);
        found.Take(pickup);
        return found;
    }

    private static ItemPickupBase BaseOf(ItemType type) => type switch
    {
        ItemType.Jailbird => new BaseJailbirdPickup(),
        ItemType.GrenadeHE or ItemType.GrenadeFlash => new TimedGrenadePickup(),
        ItemType.SCP018 => new Scp018Projectile(),
        ItemType.SCP2176 => new Scp2176Projectile(),
        ItemType.SCP244a or ItemType.SCP244b => new Scp244DeployablePickup(),
        _ => new ItemPickupBase(),
    };

    /// <summary>With everything that <see cref="Base"/> tells. Null when there is no such pickup.</summary>
    internal static Pickup? At(uint netId)
    {
        if (!SdkPickups.List.Where(pickup => pickup.NetId == netId).Select(pickup => (SdkPickup?)pickup).FirstOrDefault().HasValue)
            return null;
        Pickup found = List.First(pickup => pickup.Base.netId == netId);
        found.Base.Info = new(found.Type, found.Weight, found.Serial, found.IsLocked) { InUse = found.IsInUse };
        return found;
    }

    private static Pickup Make(ItemType type, ushort serial, Vector3 position, ItemPickupBase pickup) => type switch
    {
        ItemType.SCP244a or ItemType.SCP244b => new Scp244Pickup(type, serial, position, pickup),
        ItemType.Jailbird => new JailbirdPickup(type, serial, position, pickup),
        ItemType.MicroHID => new MicroHIDPickup(type, serial, position, pickup),
        ItemType.SCP330 => new Scp330Pickup(type, serial, position, pickup),
        ItemType.Radio => new RadioPickup(type, serial, position, pickup),
        _ when type.IsFirearm() => new FirearmPickup(type, serial, position, pickup),
        _ => type.CategoryOf() switch
        {
            ItemCategory.Ammo => new AmmoPickup(type, serial, position, pickup),
            ItemCategory.Armor => new BodyArmorPickup(type, serial, position, pickup),
            ItemCategory.Keycard => new KeycardPickup(type, serial, position, pickup),
            _ => new Pickup(type, serial, position, pickup),
        },
    };

    internal static void ForgetAll()
    {
        Known.Clear();
        _listed = [];
        _listedAt = -1;
    }

    private static void ReadAll()
    {
        _listed = SdkPickups.List.ToDictionary(pickup => pickup.NetId);
        _listedAt = ServerTurn.Frame;
        foreach (uint gone in Known.Keys.Where(netId => !_listed.ContainsKey(netId)).ToArray())
            Known.Remove(gone);
    }

    /// <summary>Those of the last frame while the server cannot be asked.</summary>
    public static IReadOnlyCollection<Pickup> List
    {
        get
        {
            if (ServerTurn.IsOpen)
                ReadAll();
            return [.. _listed.Values.Select(Of)];
        }
    }

    public static Pickup? Get(ushort itemSerial) => List.FirstOrDefault(pickup => pickup.Serial == itemSerial);
    public static bool TryGet(ushort itemSerial, [NotNullWhen(true)] out Pickup? pickup) => (pickup = Get(itemSerial)) is not null;

    public ItemPickupBase Base { get; } = new();
    public GameObject GameObject => Base.gameObject;
    public Transform Transform => Base.transform;
    internal Vector3 Size => _scale;
    public ItemType Type { get; }
    public ItemCategory Category => Type.CategoryOf();
    public ushort Serial => _pickup?.Serial ?? _serial;
    /// <summary>Only known of what a player has dropped since the plugins are there.</summary>
    public Player? LastOwner { get; internal set; }

    /// <summary>Whether it was there and is gone.</summary>
    public bool IsDestroyed
    {
        get
        {
            Read();
            return _isDestroyed;
        }
    }

    public bool IsSpawned => Read() && !_isDestroyed;

    public Vector3 Position
    {
        get
        {
            Read();
            return _position;
        }
        set
        {
            _position = value;
            Change(pickup => pickup.TrySetPosition(new(value.x, value.y, value.z)));
        }
    }

    public Quaternion Rotation
    {
        get
        {
            Read();
            return _rotation;
        }
        set
        {
            _rotation = value;
            Change(pickup => pickup.TrySetRotation(new(value.x, value.y, value.z, value.w)));
        }
    }

    /// <summary>Nobody can pick up a locked one.</summary>
    public bool IsLocked
    {
        get => Read() && _pickup is { IsLocked: true };
        set => Change(pickup => pickup.TrySetLocked(value));
    }

    private protected ushort SavedAmmo => Read() ? _pickup?.SavedAmmo ?? 0 : (ushort)0;

    public bool IsInUse => Details.IsInUse;

    /// <summary>Null outside of rooms. In events that hold an action, the one that was read last.</summary>
    public Room? Room => Details is { Weight: > 0 } known ? Room.At(known.Room) : null;

    /// <summary>It changes how long picking up takes, not how the pickup falls.</summary>
    public float Weight
    {
        get => Details.Weight;
        set => Change(pickup => pickup.TrySetWeight(value));
    }

    /// <summary>For placing and pushing it.</summary>
    public Rigidbody? Rigidbody => field ??= new Rigidbody(new Body(this)) { Real = Base.Real };

    private protected sdk::SLForge.SDK.Features.Items.PickupDetails Details
    {
        get
        {
            if (Read() && ServerTurn.IsOpen && _pickup is { } pickup && pickup.TryReadDetails(out var details))
                _details = details;
            return _details;
        }
    }
    private sdk::SLForge.SDK.Features.Items.PickupDetails _details;

    /// <summary>Now, or once the pickup is there and the server can be used.</summary>
    private protected void Change(Action<SdkPickup> change)
    {
        if (_pickup is null && _serial == 0 && Base.netId == 0)
            _afterSpawn.Add(change);
        else
            ServerTurn.Do(() =>
            {
                if (Read() && _pickup is { } pickup)
                    change(pickup);
                // What the plugin has set counts until the next frame.
                _readAt = ServerTurn.Frame;
            });
    }

    /// <summary>Brings it up to date, once a frame. Whether the server knows it.</summary>
    private bool Read()
    {
        if (_isDestroyed || !ServerTurn.IsOpen || _readAt == ServerTurn.Frame || (_serial == 0 && Base.netId == 0))
            return !_isDestroyed && _pickup is not null;
        if (_listedAt != ServerTurn.Frame)
            ReadAll();
        if (!TryFind(out SdkPickup found))
        {
            // It may have come since this frame's list.
            ReadAll();
            if (!TryFind(out found))
            {
                _isDestroyed = _pickup is not null;
                return false;
            }
        }
        Take(found);
        return true;
    }

    private bool TryFind(out SdkPickup found)
    {
        if (Base.netId != 0)
            return _listed.TryGetValue(Base.netId, out found);
        found = _listed.Values.FirstOrDefault(pickup => pickup.Serial == _serial);
        return found.IsAssigned;
    }

    private void Take(SdkPickup pickup)
    {
        _pickup = pickup;
        if (_readAt == ServerTurn.Frame)
            return;
        _position = From(pickup.Position);
        _rotation = new(pickup.Rotation.X, pickup.Rotation.Y, pickup.Rotation.Z, pickup.Rotation.W);
        Base.netId = pickup.NetId;
        _readAt = ServerTurn.Frame;
    }

    private static Vector3 From(System.Numerics.Vector3 value) => new(value.X, value.Y, value.Z);

    // An unset rotation is all zeros.
    private System.Numerics.Quaternion? Turned =>
        _rotation is { x: 0, y: 0, z: 0, w: 0 } ? null : new(_rotation.x, _rotation.y, _rotation.z, _rotation.w);

    public static Pickup? Create(ItemType type, Vector3 position) => Create(type, position, default, Vector3.one);
    public static Pickup? Create(ItemType type, Vector3 position, Quaternion rotation) => Create(type, position, rotation, Vector3.one);
    public static Pickup? Create(ItemType type, Vector3 position, Quaternion rotation, Vector3 scale) => Create(type, position, rotation, scale, true);

    /// <summary>One in another size still falls like one of the usual size.</summary>
    public static Pickup? Create(ItemType type, Vector3 position, Quaternion rotation, Vector3 scale, bool networkSpawn = true)
    {
        if (type == ItemType.None)
            return null;
        Pickup pickup = Make(type, 0, position, BaseOf(type));
        (pickup._rotation, pickup._scale) = (rotation, scale);
        if (networkSpawn)
            pickup.Spawn();
        return pickup;
    }

    public virtual void Spawn() => ServerTurn.Do(() =>
    {
        if (_pickup is not null || _isDestroyed
            || !SdkPickups.TrySpawn((SdkItemType)Type, new(_position.x, _position.y, _position.z),
                Turned ?? System.Numerics.Quaternion.Identity, new(_scale.x, _scale.y, _scale.z), out SdkPickup pickup))
            return;
        Take(pickup);
        Known[pickup.NetId] = this;
        foreach (Action<SdkPickup> change in _afterSpawn)
            change(pickup);
        _afterSpawn.Clear();
    });

    public void Destroy()
    {
        ServerTurn.Do(() =>
        {
            if (Read() && _pickup is { } pickup)
                pickup.TryDestroy();
            _isDestroyed = true;
        });
    }

    public override string ToString() => $"[{GetType().Name}: Type={Type}, Serial={Serial}, Position={Position}]";

    private sealed class Body(Pickup pickup) : IBody
    {
        public Vector3 Position { get => pickup.Position; set => pickup.Position = value; }
        public Quaternion Rotation { get => pickup.Rotation; set => pickup.Rotation = value; }
        public Vector3 Velocity
        {
            get => From(pickup.Details.Velocity);
            set => pickup.Change(moved => moved.TrySetVelocity(new(value.x, value.y, value.z)));
        }
        public Vector3 AngularVelocity
        {
            get => From(pickup.Details.AngularVelocity);
            set => pickup.Change(moved => moved.TrySetAngularVelocity(new(value.x, value.y, value.z)));
        }
        public float Mass => pickup.Weight;
    }
}

public class FirearmPickup : Pickup
{
    internal FirearmPickup(ItemType type, ushort serial, Vector3 position, ItemPickupBase pickup) : base(type, serial, position, pickup) { }

    /// <summary>The server makes the code valid.</summary>
    public uint AttachmentCode
    {
        get => Details.AttachmentCode;
        set => Change(pickup => pickup.TrySetAttachments(value));
    }
}

public class AmmoPickup : Pickup
{
    internal AmmoPickup(ItemType type, ushort serial, Vector3 position, ItemPickupBase pickup) : base(type, serial, position, pickup) { }

    public ushort Ammo
    {
        get => SavedAmmo;
        set => Change(pickup => pickup.TrySetAmmo(value));
    }
}

public class BodyArmorPickup : Pickup
{
    internal BodyArmorPickup(ItemType type, ushort serial, Vector3 position, ItemPickupBase pickup) : base(type, serial, position, pickup) { }
}

public class KeycardPickup : Pickup
{
    internal KeycardPickup(ItemType type, ushort serial, Vector3 position, ItemPickupBase pickup) : base(type, serial, position, pickup) { }
}

public class Scp330Pickup : Pickup
{
    internal Scp330Pickup(ItemType type, ushort serial, Vector3 position, ItemPickupBase pickup) : base(type, serial, position, pickup) { }
}

public class RadioPickup : Pickup
{
    internal RadioPickup(ItemType type, ushort serial, Vector3 position, ItemPickupBase pickup) : base(type, serial, position, pickup) { }
}

public class MicroHIDPickup : Pickup
{
    internal MicroHIDPickup(ItemType type, ushort serial, Vector3 position, ItemPickupBase pickup) : base(type, serial, position, pickup) { }
}

public class JailbirdPickup : Pickup
{
    internal JailbirdPickup(ItemType type, ushort serial, Vector3 position, ItemPickupBase pickup) : base(type, serial, position, pickup) { }
}

public class Scp244Pickup : Pickup
{
    private bool _isSpawned;

    internal Scp244Pickup(ItemType type, ushort serial, Vector3 position, ItemPickupBase pickup) : base(type, serial, position, pickup) =>
        _isSpawned = pickup.netId != 0;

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

public class Projectile : Pickup
{
    internal Projectile(ItemType type, ushort serial, Vector3 position, ThrownProjectile projectile) : base(type, serial, position, projectile) { }
    public new ThrownProjectile Base => (ThrownProjectile)base.Base;
}

public class TimedGrenadeProjectile : Projectile
{
    private TimedGrenadeProjectile(ItemType type, ushort serial, Vector3 position, uint netId) : base(type, serial, position, ThrownProjectile.New(type, netId)) { }

    internal static TimedGrenadeProjectile Of(ItemType type, ushort serial, Vector3 position, uint netId) => new(type, serial, position, netId);

    public new TimeGrenade Base => (TimeGrenade)base.Base;

    /// <summary>A frag or flash grenade. It needs an owner; the server knows none without.</summary>
    public static TimedGrenadeProjectile? SpawnActive(Vector3 pos, ItemType type, Player? owner = null, double timeOverride = -1d) =>
        owner is not null && SdkMap.TrySpawnGrenade((SdkItemType)type, new(pos.x, pos.y, pos.z), owner.Sdk, (float)timeOverride)
            ? new TimedGrenadeProjectile(type, 0, pos, 0)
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
