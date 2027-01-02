using System.Diagnostics.CodeAnalysis;
using System.Text.Json;
using AdminToys;
using LabApi.Features.Enums;
using UnityEngine;

namespace LabApi.Features.Wrappers;

/// <summary>
/// Something a plugin or an admin has placed. The server does not tell what such a toy looks like, so for one that
/// somebody else has placed, its properties show the usual values until they are set.
/// </summary>
public class AdminToy
{
    private static readonly Dictionary<uint, AdminToy> Known = [];
    /// <summary>Those under an object of a plugin, which they follow.</summary>
    private static readonly List<AdminToy> Led = [];

    private readonly string _kind;
    private readonly Dictionary<string, object> _values = [];
    private bool _isMine, _isWanted, _isGone;
    private uint _id;
    private Vector3 _position, _scale = Vector3.one;
    private Quaternion _rotation = Quaternion.identity;
    private Transform? _parent;
    private (Vector3, Quaternion, Vector3) _sent;

    internal AdminToy(string kind, AdminToyBase toy)
    {
        (_kind, Base) = (kind, toy);
        Base.Real = new ToyPlace(this);
    }

    internal static void ForgetAll()
    {
        foreach (AdminToy toy in Known.Values)
            toy._isGone = true;
        Known.Clear();
        Led.Clear();
    }

    internal static AdminToy? Find(uint id)
    {
        if (Known.TryGetValue(id, out AdminToy? known))
            return known;
        if (!ToyState.All.Now.TryGetValue(id, out ToyState? state))
            return null;
        AdminToy toy = state.Kind switch
        {
            "PrimitiveObjectToy" => new PrimitiveObjectToy(state.Kind),
            "LightSourceToy" => new LightSourceToy(state.Kind),
            "TextToy" => new TextToy(state.Kind),
            "SpeakerToy" => new SpeakerToy(state.Kind),
            "CapybaraToy" => new CapybaraToy(state.Kind),
            "InvisibleInteractableToy" => new InteractableToy(state.Kind),
            "WaypointToy" => new WaypointToy(state.Kind),
            _ when state.Kind.EndsWith("CameraToy") => new CameraToy(state.Kind),
            _ => new ShootingTargetToy(state.Kind),
        };
        (toy._id, toy.Base.netId) = (id, id);
        return Known[id] = toy;
    }

    public static IReadOnlyCollection<AdminToy> List =>
        [.. ToyState.All.Now.Keys.Concat(Known.Keys).Distinct().ToArray().Select(Find).OfType<AdminToy>().Where(toy => !toy.IsDestroyed)];
    public static AdminToy? Get(AdminToyBase? adminToyBase) => adminToyBase is null ? null : Find(adminToyBase.netId);
    public static bool TryGet(AdminToyBase? adminToyBase, [NotNullWhen(true)] out AdminToy? adminToy) => (adminToy = Get(adminToyBase)) is not null;

    private protected static T Make<T>(T toy, Vector3 position, Quaternion rotation, Vector3 scale, Transform? parent, bool spawn) where T : AdminToy
    {
        toy._isMine = true;
        (toy._position, toy._rotation, toy._scale) = (position, rotation, scale);
        if (parent is not null)
            toy.Parent = parent;
        if (spawn)
            toy.Spawn();
        return toy;
    }

    public AdminToyBase Base { get; }
    public GameObject GameObject => Base.gameObject;
    public Transform Transform => Base.transform;
    private protected string Kind => _kind;

    /// <summary>Also once the round it was in is over.</summary>
    public bool IsDestroyed => _isGone || (_id != 0 && ServerTurn.IsOpen && _spawnedAt != ServerTurn.Frame && !ToyState.All.Now.ContainsKey(_id));
    private int _spawnedAt = -1;

    private ToyState? Foreign => _isMine ? null : ToyState.All.Now.GetValueOrDefault(_id);

    /// <summary>Counts from the <see cref="Parent"/>, if there is one.</summary>
    public virtual Vector3 Position
    {
        get => Foreign is { } state ? GameWorld.Vector(state.Position) : _position;
        set => Place(value, Rotation, Scale);
    }
    /// <inheritdoc cref="Position"/>
    public virtual Quaternion Rotation
    {
        get => Foreign is { } state ? GameWorld.Turn(state.Rotation) : _rotation;
        set => Place(Position, value, Scale);
    }
    /// <inheritdoc cref="Position"/>
    public virtual Vector3 Scale
    {
        get => Foreign is { Scale: not null } state ? GameWorld.Vector(state.Scale) : _scale;
        set => Place(Position, Rotation, value);
    }

    private void Place(Vector3 position, Quaternion rotation, Vector3 scale)
    {
        // From here on the plugin knows best.
        _isMine = true;
        (_position, _rotation, _scale) = (position, rotation, scale);
        Send();
    }

    /// <summary>An object of the plugin or another toy. The toy keeps its numbers and counts them from there.</summary>
    public Transform? Parent
    {
        get => _parent;
        set
        {
            _isMine = true;
            Led.Remove(this);
            _parent = value;
            if (value is not null && ToyOf(value) is null)
                Led.Add(this);
            SendParent();
            Send();
        }
    }

    private static AdminToy? ToyOf(Transform transform) => transform.gameObject.GetComponent<AdminToyBase>() is { } toy
        ? (toy.Real as ToyPlace)?.Toy : null;

    private (Vector3 Position, Quaternion Rotation, Vector3 Scale) Wanted => _parent is { Destroyed: false } above && ToyOf(above) is null
        ? (above.TransformPoint(_position), above.rotation * _rotation, Vector3.Scale(above.lossyScale, _scale))
        : (_position, _rotation, _scale);

    private void Send() => ServerTurn.Do(() =>
    {
        if (_id == 0 || _isGone || Wanted == _sent)
            return;
        var (position, rotation, scale) = Wanted;
        if (position != _sent.Item1)
            Ask("position", GameWorld.Numbers(position));
        if (rotation != _sent.Item2)
            Ask("rotation", GameWorld.Numbers(rotation));
        if (scale != _sent.Item3)
            Ask("scale", GameWorld.Numbers(scale));
        _sent = (position, rotation, scale);
    });

    private void SendParent() => ServerTurn.Do(() =>
    {
        if (_id != 0 && !_isGone)
            Ask("parent", _parent is { } above && ToyOf(above) is { } toy ? toy._id : 0u);
    });

    private void Ask(string field, object value) => GameWorld.Ask<JsonElement>(new { Op = "set_toy", Id = _id, Field = field, Value = value });

    /// <summary>Lets toys follow the objects they are under. They go away with them, and with their own object.</summary>
    internal static void Follow()
    {
        foreach (AdminToy toy in Known.Values.Concat(Led).Distinct().ToArray())
            if (toy.Base.Destroyed || toy._parent is { Destroyed: true })
                toy.Destroy();
            else if (Led.Contains(toy))
                toy.Send();
    }

    private protected T Value<T>(string field, T otherwise) => _values.TryGetValue(field, out object? value) ? (T)value : otherwise;

    /// <param name="sent">As the server reads it, if not as it is.</param>
    private protected void Set<T>(string field, T value, object? sent = null) where T : notnull
    {
        _values[field] = value;
        _toSend[field] = sent ?? value;
        ServerTurn.Do(() =>
        {
            if (_id != 0 && !_isGone)
                Ask(field, _toSend[field]);
        });
    }
    private readonly Dictionary<string, object> _toSend = [];

    public byte MovementSmoothing { get => Value("smoothing", Foreign?.Smoothing ?? 0); set => Set("smoothing", value); }
    /// <summary>Players do not look for changes of its place then.</summary>
    public bool IsStatic { get => Value("static", Foreign?.IsStatic ?? false); set => Set("static", value); }

    /// <summary>Only for one that was created without being spawned.</summary>
    public void Spawn()
    {
        if (_isWanted || _isGone || _id != 0)
            return;
        _isWanted = true;
        ServerTurn.Do(() =>
        {
            if (_isGone)
                return;
            _sent = Wanted;
            var (position, rotation, scale) = _sent;
            float[] pose = [.. GameWorld.Numbers(position), .. GameWorld.Numbers(rotation), .. GameWorld.Numbers(scale)];
            _id = GameWorld.Ask<uint?>(new { Op = "spawn_toy", Kind = _kind, Pose = pose }) ?? 0;
            if (_id == 0)
            {
                _isGone = true;
                return;
            }
            (Base.netId, _spawnedAt, Known[_id]) = (_id, ServerTurn.Frame, this);
            foreach ((string field, object value) in _toSend)
                Ask(field, value);
            if (_parent is not null)
                SendParent();
        });
    }

    public void Destroy()
    {
        if (_isGone)
            return;
        _isGone = true;
        Led.Remove(this);
        Known.Remove(_id);
        ServerTurn.Do(() =>
        {
            if (_id != 0)
                GameWorld.Ask<JsonElement>(new { Op = "destroy_toy", Id = _id });
        });
    }

    public override string ToString() => $"[{GetType().Name}: Position={Position}, Rotation={Rotation}, Scale={Scale}, IsDestroyed={IsDestroyed}]";
}

internal sealed class ToyPlace(AdminToy toy) : IPlace
{
    public AdminToy Toy => toy;
    public uint Id => toy.Base.netId;
    public string Name => toy.GetType().Name;
    public bool Exists => !toy.IsDestroyed;
    public Vector3 Position { get => toy.Position; set => toy.Position = value; }
    public Quaternion Rotation { get => toy.Rotation; set => toy.Rotation = value; }
    public Vector3 Scale { get => toy.Scale; set => toy.Scale = value; }
    public void Destroy() => toy.Destroy();
    public void Fill(GameObject owner)
    {
        if (toy.Base.Owner is null)
            owner.Attach(toy.Base);
    }
}

/// <summary>A ball, a cube and the like.</summary>
public class PrimitiveObjectToy : AdminToy
{
    internal PrimitiveObjectToy(string kind) : base(kind, new AdminToys.PrimitiveObjectToy()) { }
    public new AdminToys.PrimitiveObjectToy Base => (AdminToys.PrimitiveObjectToy)base.Base;
    public static new IReadOnlyCollection<PrimitiveObjectToy> List => [.. AdminToy.List.OfType<PrimitiveObjectToy>()];
    public static PrimitiveObjectToy? Get(AdminToys.PrimitiveObjectToy? toy) => List.FirstOrDefault(known => known.Base == toy);

    public static PrimitiveObjectToy? Create(Transform? parent = null, bool networkSpawn = true) => Create(Vector3.zero, parent, networkSpawn);
    public static PrimitiveObjectToy? Create(Vector3 position, Transform? parent = null, bool networkSpawn = true) => Create(position, Quaternion.identity, parent, networkSpawn);
    public static PrimitiveObjectToy? Create(Vector3 position, Quaternion rotation, Transform? parent = null, bool networkSpawn = true) => Create(position, rotation, Vector3.one, parent, networkSpawn);
    public static PrimitiveObjectToy? Create(Vector3 position, Quaternion rotation, Vector3 scale, Transform? parent = null, bool networkSpawn = true) =>
        Make(new PrimitiveObjectToy("PrimitiveObjectToy"), position, rotation, scale, parent, networkSpawn);

    public PrimitiveType Type { get => Value("type", PrimitiveType.Sphere); set => Set("type", value, (int)value); }
    public Color Color { get => Value("color", Color.gray); set => Set("color", value, Parts(value)); }
    public PrimitiveFlags Flags
    {
        get => Value("flags", PrimitiveFlags.Collidable | PrimitiveFlags.Visible);
        set => Set("flags", value, (int)value);
    }

    internal static float[] Parts(Color color) => [color.r, color.g, color.b, color.a];
}

public class LightSourceToy : AdminToy
{
    internal LightSourceToy(string kind) : base(kind, new AdminToys.LightSourceToy()) { }
    public new AdminToys.LightSourceToy Base => (AdminToys.LightSourceToy)base.Base;
    public static new IReadOnlyCollection<LightSourceToy> List => [.. AdminToy.List.OfType<LightSourceToy>()];
    public static LightSourceToy? Get(AdminToys.LightSourceToy? toy) => List.FirstOrDefault(known => known.Base == toy);

    public static LightSourceToy? Create(Transform? parent = null, bool networkSpawn = true) => Create(Vector3.zero, parent, networkSpawn);
    public static LightSourceToy? Create(Vector3 position, Transform? parent = null, bool networkSpawn = true) => Create(position, Quaternion.identity, parent, networkSpawn);
    public static LightSourceToy? Create(Vector3 position, Quaternion rotation, Transform? parent = null, bool networkSpawn = true) => Create(position, rotation, Vector3.one, parent, networkSpawn);
    public static LightSourceToy? Create(Vector3 position, Quaternion rotation, Vector3 scale, Transform? parent = null, bool networkSpawn = true) =>
        Make(new LightSourceToy("LightSourceToy"), position, rotation, scale, parent, networkSpawn);

    public float Intensity { get => Value("LightIntensity", 1f); set => Set("LightIntensity", value); }
    public float Range { get => Value("LightRange", 10f); set => Set("LightRange", value); }
    public Color Color { get => Value("LightColor", Color.white); set => Set("LightColor", value, PrimitiveObjectToy.Parts(value)); }
    public LightShadows ShadowType { get => Value("ShadowType", LightShadows.None); set => Set("ShadowType", value, (int)value); }
    public float ShadowStrength { get => Value("ShadowStrength", 1f); set => Set("ShadowStrength", value); }
    public LightType Type { get => Value("LightType", LightType.Point); set => Set("LightType", value, (int)value); }
    public LightShape Shape { get => Value("LightShape", LightShape.Cone); set => Set("LightShape", value, (int)value); }
    public float SpotAngle { get => Value("SpotAngle", 30f); set => Set("SpotAngle", value); }
    public float InnerSpotAngle { get => Value("InnerSpotAngle", 21.8f); set => Set("InnerSpotAngle", value); }
}

/// <summary>Text that stands in the world.</summary>
public class TextToy : AdminToy
{
    internal TextToy(string kind) : base(kind, new AdminToys.TextToy()) { }
    public new AdminToys.TextToy Base => (AdminToys.TextToy)base.Base;
    public static new IReadOnlyCollection<TextToy> List => [.. AdminToy.List.OfType<TextToy>()];
    public static TextToy? Get(AdminToys.TextToy? toy) => List.FirstOrDefault(known => known.Base == toy);

    public static TextToy? Create(Transform? parent = null, bool networkSpawn = true) => Create(Vector3.zero, parent, networkSpawn);
    public static TextToy? Create(Vector3 position, Transform? parent = null, bool networkSpawn = true) => Create(position, Quaternion.identity, parent, networkSpawn);
    public static TextToy? Create(Vector3 position, Quaternion rotation, Transform? parent = null, bool networkSpawn = true) => Create(position, rotation, Vector3.one, parent, networkSpawn);
    public static TextToy? Create(Vector3 position, Quaternion rotation, Vector3 scale, Transform? parent = null, bool networkSpawn = true) =>
        Make(new TextToy("TextToy"), position, rotation, scale, parent, networkSpawn);

    public static readonly Vector2 DefaultDisplaySize = new(200, 50);

    /// <summary>With <c>{0}</c> and so on for the arguments.</summary>
    public string TextFormat { get => Value("text", string.Empty); set => Set("text", value ?? string.Empty); }
    public Vector2 DisplaySize { get => Value("size", DefaultDisplaySize); set => Set("size", value, new[] { value.x, value.y }); }
}

/// <summary>A place that sound comes from. The bridge cannot play sound yet.</summary>
public class SpeakerToy : AdminToy
{
    internal SpeakerToy(string kind) : base(kind, new AdminToys.SpeakerToy()) { }
    public new AdminToys.SpeakerToy Base => (AdminToys.SpeakerToy)base.Base;
    public static new IReadOnlyCollection<SpeakerToy> List => [.. AdminToy.List.OfType<SpeakerToy>()];
    public static SpeakerToy? Get(AdminToys.SpeakerToy? toy) => List.FirstOrDefault(known => known.Base == toy);

    public static SpeakerToy? Create(Transform? parent = null, bool networkSpawn = true) => Create(Vector3.zero, parent, networkSpawn);
    public static SpeakerToy? Create(Vector3 position, Transform? parent = null, bool networkSpawn = true) => Create(position, Quaternion.identity, parent, networkSpawn);
    public static SpeakerToy? Create(Vector3 position, Quaternion rotation, Transform? parent = null, bool networkSpawn = true) => Create(position, rotation, Vector3.one, parent, networkSpawn);
    public static SpeakerToy? Create(Vector3 position, Quaternion rotation, Vector3 scale, Transform? parent = null, bool networkSpawn = true) =>
        Make(new SpeakerToy("SpeakerToy"), position, rotation, scale, parent, networkSpawn);

    public byte ControllerId { get => Value("controller", (byte)0); set => Set("controller", value); }
    /// <summary>Whether it is louder from near.</summary>
    public bool IsSpatial { get => Value("IsSpatial", true); set => Set("IsSpatial", value); }
    public float Volume { get => Value("Volume", 1f); set => Set("Volume", value); }
    public float MinDistance { get => Value("MinDistance", 1f); set => Set("MinDistance", value); }
    public float MaxDistance { get => Value("MaxDistance", 15f); set => Set("MaxDistance", value); }

    /// <summary>Nothing is heard.</summary>
    [NotYet]
    public void Play(float[] samples, bool queue = true, bool loop = false) { }
    public void Stop() => Stop(ControllerId);
    /// <summary>There is never anything to stop.</summary>
    public static void Stop(byte controllerId) { }
}

public class CapybaraToy : AdminToy
{
    internal CapybaraToy(string kind) : base(kind, new AdminToys.CapybaraToy()) { }
    public new AdminToys.CapybaraToy Base => (AdminToys.CapybaraToy)base.Base;
    public static new IReadOnlyCollection<CapybaraToy> List => [.. AdminToy.List.OfType<CapybaraToy>()];
    public static CapybaraToy? Get(AdminToys.CapybaraToy? toy) => List.FirstOrDefault(known => known.Base == toy);

    public static CapybaraToy? Create(Transform? parent = null, bool networkSpawn = true) => Create(Vector3.zero, parent, networkSpawn);
    public static CapybaraToy? Create(Vector3 position, Transform? parent = null, bool networkSpawn = true) => Create(position, Quaternion.identity, parent, networkSpawn);
    public static CapybaraToy? Create(Vector3 position, Quaternion rotation, Transform? parent = null, bool networkSpawn = true) => Create(position, rotation, Vector3.one, parent, networkSpawn);
    public static CapybaraToy? Create(Vector3 position, Quaternion rotation, Vector3 scale, Transform? parent = null, bool networkSpawn = true) =>
        Make(new CapybaraToy("CapybaraToy"), position, rotation, scale, parent, networkSpawn);

    public bool CollidersEnabled { get => Value("collisions", true); set => Set("collisions", value); }
}

/// <summary>Something one cannot see but use.</summary>
public class InteractableToy : AdminToy
{
    internal InteractableToy(string kind) : base(kind, new InvisibleInteractableToy()) { }
    public new InvisibleInteractableToy Base => (InvisibleInteractableToy)base.Base;
    public static new IReadOnlyCollection<InteractableToy> List => [.. AdminToy.List.OfType<InteractableToy>()];
    public static InteractableToy? Get(InvisibleInteractableToy? toy) => List.FirstOrDefault(known => known.Base == toy);

    public static InteractableToy? Create(Transform? parent = null, bool networkSpawn = true) => Create(Vector3.zero, parent, networkSpawn);
    public static InteractableToy? Create(Vector3 position, Transform? parent = null, bool networkSpawn = true) => Create(position, Quaternion.identity, parent, networkSpawn);
    public static InteractableToy? Create(Vector3 position, Quaternion rotation, Transform? parent = null, bool networkSpawn = true) => Create(position, rotation, Vector3.one, parent, networkSpawn);
    public static InteractableToy? Create(Vector3 position, Quaternion rotation, Vector3 scale, Transform? parent = null, bool networkSpawn = true) =>
        Make(new InteractableToy("InvisibleInteractableToy"), position, rotation, scale, parent, networkSpawn);

    /// <summary>Somebody has used it, which takes no time.</summary>
    public event Action<Player>? OnInteracted;
    /// <summary>Somebody has held the key for as long as it takes.</summary>
    public event Action<Player>? OnSearched;

    internal void Used(Player player) => OnInteracted?.Invoke(player);
    internal void Searched(Player player) => OnSearched?.Invoke(player);

    public InvisibleInteractableToy.ColliderShape Shape
    {
        get => Value("shape", InvisibleInteractableToy.ColliderShape.Box);
        set => Set("shape", value, (int)value);
    }
    /// <summary>Seconds.</summary>
    public float InteractionDuration { get => Value("duration", 0f); set => Set("duration", value); }
    public bool IsLocked { get => Value("locked", false); set => Set("locked", value); }
    public bool CanSearch => InteractionDuration > 0 && !IsLocked;
}

public class ShootingTargetToy : AdminToy
{
    internal ShootingTargetToy(string kind) : base(kind, new ShootingTarget()) { }
    public new ShootingTarget Base => (ShootingTarget)base.Base;
    public static new IReadOnlyCollection<ShootingTargetToy> List => [.. AdminToy.List.OfType<ShootingTargetToy>()];
    public static ShootingTargetToy? Get(ShootingTarget? toy) => List.FirstOrDefault(known => known.Base == toy);

    public static ShootingTargetToy? Create(Transform? parent = null, bool networkSpawn = true) => Create(Vector3.zero, parent, networkSpawn);
    public static ShootingTargetToy? Create(Vector3 position, Transform? parent = null, bool networkSpawn = true) => Create(position, Quaternion.identity, parent, networkSpawn);
    public static ShootingTargetToy? Create(Vector3 position, Quaternion rotation, Transform? parent = null, bool networkSpawn = true) => Create(position, rotation, Vector3.one, parent, networkSpawn);
    public static ShootingTargetToy? Create(Vector3 position, Quaternion rotation, Vector3 scale, Transform? parent = null, bool networkSpawn = true) =>
        Create(ShootingTargetToyType.Sport, position, rotation, scale, parent, networkSpawn);
    public static ShootingTargetToy? Create(ShootingTargetToyType type, Vector3 position, Quaternion rotation, Vector3 scale, Transform? parent = null, bool networkSpawn = true) =>
        Make(new ShootingTargetToy(KindOf(type)), position, rotation, scale, parent, networkSpawn);

    private static string KindOf(ShootingTargetToyType type) => type switch
    {
        ShootingTargetToyType.Binary => "binaryTargetPrefab",
        ShootingTargetToyType.DBoy => "dboyTargetPrefab",
        _ => "sportTargetPrefab",
    };

    public ShootingTargetToyType SpawnableType => Kind switch
    {
        "binaryTargetPrefab" => ShootingTargetToyType.Binary,
        "dboyTargetPrefab" => ShootingTargetToyType.DBoy,
        _ => ShootingTargetToyType.Sport,
    };
}

/// <summary>One that SCP-079 can use.</summary>
public class CameraToy : AdminToy
{
    internal CameraToy(string kind) : base(kind, new Scp079CameraToy()) { }
    public new Scp079CameraToy Base => (Scp079CameraToy)base.Base;
    public static new IReadOnlyCollection<CameraToy> List => [.. AdminToy.List.OfType<CameraToy>()];
    public static CameraToy? Get(Scp079CameraToy? toy) => List.FirstOrDefault(known => known.Base == toy);

    public static CameraToy? Create(Transform? parent = null, bool networkSpawn = true) => Create(Vector3.zero, parent, networkSpawn);
    public static CameraToy? Create(Vector3 position, Transform? parent = null, bool networkSpawn = true) => Create(position, Quaternion.identity, parent, networkSpawn);
    public static CameraToy? Create(Vector3 position, Quaternion rotation, Transform? parent = null, bool networkSpawn = true) => Create(position, rotation, Vector3.one, parent, networkSpawn);
    public static CameraToy? Create(Vector3 position, Quaternion rotation, Vector3 scale, Transform? parent = null, bool networkSpawn = true) =>
        Create(CameraToyType.Sz, position, rotation, scale, parent, networkSpawn);
    public static CameraToy? Create(CameraToyType type, Vector3 position, Quaternion rotation, Vector3 scale, Transform? parent = null, bool networkSpawn = true) =>
        Make(new CameraToy($"{type switch { CameraToyType.None => CameraToyType.Sz, _ => type }}CameraToy"), position, rotation, scale, parent, networkSpawn);

    public CameraToyType SpawnableType => Enum.TryParse(Kind.Replace("CameraToy", ""), out CameraToyType type) ? type : CameraToyType.None;
}

/// <summary>What stands in it moves smoothly along with it.</summary>
public class WaypointToy : AdminToy
{
    internal WaypointToy(string kind) : base(kind, new AdminToys.WaypointToy()) { }
    public new AdminToys.WaypointToy Base => (AdminToys.WaypointToy)base.Base;
    public static new IReadOnlyCollection<WaypointToy> List => [.. AdminToy.List.OfType<WaypointToy>()];
    public static WaypointToy? Get(AdminToys.WaypointToy? toy) => List.FirstOrDefault(known => known.Base == toy);

    public static WaypointToy? Create(Transform? parent = null, bool networkSpawn = true) => Create(Vector3.zero, parent, networkSpawn);
    public static WaypointToy? Create(Vector3 position, Transform? parent = null, bool networkSpawn = true) => Create(position, Quaternion.identity, parent, networkSpawn);
    public static WaypointToy? Create(Vector3 position, Quaternion rotation, Transform? parent = null, bool networkSpawn = true) => Create(position, rotation, Vector3.one, parent, networkSpawn);
    public static WaypointToy? Create(Vector3 position, Quaternion rotation, Vector3 scale, Transform? parent = null, bool networkSpawn = true) =>
        Make(new WaypointToy("WaypointToy"), position, rotation, scale, parent, networkSpawn);

    public const float MaxBounds = AdminToys.WaypointToy.MaxBounds;

    public Vector3 BoundsSize
    {
        get => Value("bounds", new Vector3(MaxBounds, MaxBounds, MaxBounds));
        set => Set("bounds", value, GameWorld.Numbers(value));
    }
    public bool VisualizeBounds { get => Value("visualize", false); set => Set("visualize", value); }
    public float PriorityBias { get => Value("priority", 0f); set => Set("priority", value); }
}
