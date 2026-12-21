using System.Diagnostics.CodeAnalysis;
using System.Numerics;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;
using SLForge.SDK.World.SceneWire;

namespace SLForge.SDK.World;

/// <summary>A logical, owner-scoped object. Not a network GameObject or UnityEngine type.</summary>
public sealed class SceneObject : IEquatable<SceneObject>
{
    // One callback table per host generation. Poses, hierarchy, active state and
    // the scheduler live in Rust. This table deliberately stores none of them.
    [ThreadStatic] static Dictionary<object, Generation>? generations;
    readonly SceneTransform transform;
    internal readonly SceneScope Scope;
    internal readonly long Id;

    SceneObject(SceneScope scope, long id)
    {
        Scope = scope;
        Id = id;
        transform = new SceneTransform(this);
    }

    sealed class Generation(object tag, IPluginEvents events)
    {
        SceneScope? active;
        IDisposable? restart;

        internal SceneScope Current()
        {
            if (active == null)
            {
                // First use only. No global hook or interest when unused.
                var next = new SceneScope(tag);
                try { restart ??= events.Server.RoundRestarted(_ => EndRound(), int.MaxValue); }
                catch { next.Wire.Dispose(); throw; }
                active = next;
            }
            active.Check();
            return active;
        }

        void EndRound()
        {
            try { active?.Retire(); }
            finally { active = null; }
        }

        internal void End()
        {
            try { EndRound(); }
            finally { restart?.Dispose(); }
        }
    }

    // Only the managed host supplies the owner tag. A background AsyncLocal
    // continuation has no entry in its thread-local generation table.
    internal static void BindPlugin(object tag, IPluginEvents events) =>
        (generations ??= new(ReferenceEqualityComparer.Instance)).Add(tag, new Generation(tag, events));

    internal static void Retire(object tag)
    {
        if (generations == null || !generations.TryGetValue(tag, out var gen)) return;
        try { gen.End(); }
        catch (Exception e) { Console.Error.WriteLine($"SLForge scene teardown: {e.Message}"); }
        finally { generations.Remove(tag); }
    }

    static SceneScope Current()
    {
        var tag = SlForgeNative.SubscriptionTag;
        if (tag == null || generations == null || !generations.TryGetValue(tag, out var gen))
            throw new ServiceCallException("stale_epoch", "A live plugin owner callback is required");
        return gen.Current();
    }

    public static SceneObject Create(string name)
    {
        var scope = Current();
        scope.CheckMutation();
        return new(scope, SceneScope.Done(scope.Wire.Create(name)));
    }

    /// <summary>Advance this owner's component phase explicitly from a server scheduler callback.
    /// No client frames or extra host tick subscriptions. The budget counts interested active components.</summary>
    public static void Advance(float deltaSeconds, int budget = 256)
    {
        var scope = Current();
        scope.CheckMutation();
        scope.Dispatch(SceneScope.Done(scope.Wire.Advance(deltaSeconds, budget)), deltaSeconds);
    }

    internal SceneView View()
    {
        Scope.Check();
        return SceneScope.Done(Scope.Wire.View(Id));
    }

    public string Name => View().Name;
    public SceneTransform Transform { get { _ = View(); return transform; } }
    public bool ActiveInHierarchy => View().Active;
    public bool ActiveSelf
    {
        get => View().ActiveSelf;
        set
        {
            Scope.CheckMutation();
            Scope.Dispatch(SceneScope.Done(Scope.Wire.Active(Id, value)));
        }
    }

    public SceneObject? Parent
    {
        get
        {
            var key = View().Parent;
            return key == 0 ? null : new(Scope, key);
        }
    }

    public IReadOnlyList<SceneObject> Children
    {
        get
        {
            Scope.Check();
            return SceneScope.Done(Scope.Wire.Children(Id)).Select(key => new SceneObject(Scope, key)).ToArray();
        }
    }

    public void SetParent(SceneObject? parent, bool keepWorldTransform)
    {
        Scope.CheckMutation();
        if (parent != null && !ReferenceEquals(Scope, parent.Scope))
            throw new ServiceCallException("stale_scene_handle", "Parent belongs to another scope");
        Scope.Dispatch(SceneScope.Done(Scope.Wire.Reparent(Id, parent?.Id ?? 0, keepWorldTransform)));
    }

    public T AddComponent<T>() where T : Component, new()
    {
        Scope.CheckMutation();
        _ = View(); // Reject a dead object before invoking plugin code in T's constructor.
        var user = new T();
        var signals = SceneScope.Done(Scope.Wire.Attach(Id, user.WantsUpdate));
        if (signals.Count == 0 || signals[0].Phase != ScenePhase.Awake)
            throw new InvalidDataException("Scene attach did not return Awake");
        user.Attach(this, signals[0].Id);
        Scope.Instances.Add(user.Key, user);
        Scope.Dispatch(signals);
        if (!Scope.Instances.ContainsKey(user.Key))
            throw new ServiceCallException("stale_scene_handle", "Object destroyed during initialization");
        return user;
    }

    /// <summary>Multiple instances are permitted. Returns a snapshot in attachment order.</summary>
    public IReadOnlyList<T> GetComponents<T>() where T : Component
    {
        _ = View();
        return Scope.Instances.Values.OfType<T>().Where(item => item.Owner.Id == Id).ToArray();
    }

    public T? GetComponent<T>() where T : Component => GetComponents<T>().FirstOrDefault();
    public bool TryGetComponent<T>([NotNullWhen(true)] out T? value) where T : Component =>
        (value = GetComponent<T>()) != null;
    public bool HasComponent<T>() where T : Component => GetComponent<T>() != null;

    public void RemoveComponent(Component component)
    {
        ArgumentNullException.ThrowIfNull(component);
        Scope.CheckMutation();
        if (!Equals(component.Owner) || !Scope.Instances.ContainsKey(component.Key))
            throw new ServiceCallException("stale_scene_handle", "Component is not attached to this object");
        Scope.Dispatch(SceneScope.Done(Scope.Wire.Remove(component.Key)));
    }

    public void Destroy() => Scope.Destroy(Id);

    public bool Equals(SceneObject? other) => other != null && other.Id == Id && ReferenceEquals(Scope, other.Scope);
    public override bool Equals(object? other) => Equals(other as SceneObject);
    public override int GetHashCode() => HashCode.Combine(Scope, Id);
}

/// <summary>Quaternion XYZW; finite, positive component-wise scale; no shear.</summary>
public sealed class SceneTransform
{
    readonly SceneObject owner;
    internal SceneTransform(SceneObject obj) => owner = obj;

    static ObjectPose Decode(ScenePose p) =>
        new(new(p.X, p.Y, p.Z), new(p.Qx, p.Qy, p.Qz, p.Qw), new(p.Sx, p.Sy, p.Sz));

    void Write(ObjectPose p, bool local)
    {
        owner.Scope.Check();
        var value = new ScenePose(p.Position.X, p.Position.Y, p.Position.Z,
            p.Rotation.X, p.Rotation.Y, p.Rotation.Z, p.Rotation.W, p.Scale.X, p.Scale.Y, p.Scale.Z);
        if (!SceneScope.Done(owner.Scope.Wire.Pose(owner.Id, local, value)))
            throw new ServiceCallException("invalid_argument", "Scene transform was rejected");
    }

    public ObjectPose World { get => Decode(owner.View().World); set => Write(value, false); }
    public ObjectPose Local { get => Decode(owner.View().Local); set => Write(value, true); }
    public Vector3 Position { get => World.Position; set => World = World with { Position = value }; }
    public Quaternion Rotation { get => World.Rotation; set => World = World with { Rotation = value }; }
    public Vector3 Scale { get => World.Scale; set => World = World with { Scale = value }; }
    public Vector3 LocalPosition { get => Local.Position; set => Local = Local with { Position = value }; }
    public Quaternion LocalRotation { get => Local.Rotation; set => Local = Local with { Rotation = value }; }
    public Vector3 LocalScale { get => Local.Scale; set => Local = Local with { Scale = value }; }
}
