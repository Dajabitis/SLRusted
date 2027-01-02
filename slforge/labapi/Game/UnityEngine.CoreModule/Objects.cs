using System.Diagnostics.CodeAnalysis;

namespace UnityEngine;

/// <summary>Marks what is only there so that plugins load. The loader names it to the owner.</summary>
[AttributeUsage(AttributeTargets.All)]
internal sealed class NotYetAttribute : Attribute;

/// <summary>An object of the game. A destroyed one equals null, as in Unity.</summary>
public class Object
{
    private static int _lastId;
    private readonly int _id = --_lastId;

    internal bool Destroyed { get; set; }

    private string _name = string.Empty;
    public string name
    {
        get => this is Component { Owner: { } owner } ? owner._name : _name;
        set => (this is Component { Owner: { } owner } ? owner : this)._name = value;
    }

    public int GetInstanceID() => _id;

    /// <summary>At the end of the frame.</summary>
    public static void Destroy(Object? obj) => Destroy(obj, 0);

    /// <summary>At the end of the frame, that many seconds later.</summary>
    public static void Destroy(Object? obj, float t)
    {
        if (obj)
            Scene.DestroyLater(obj!, t);
    }

    public static void DestroyImmediate(Object? obj)
    {
        switch (obj)
        {
            case { Destroyed: true } or null: break;
            case GameObject whole: whole.End(); break;
            case Transform: Debug.LogError("Can't destroy Transform component. Destroy the game object instead."); break;
            case Component part: part.Owner?.Remove(part); break;
        }
    }

    /// <summary>Only for objects of the game that plugins may copy, such as those in <c>NetworkClient.prefabs</c>.</summary>
    public static T Instantiate<T>(T original, Vector3 position, Quaternion rotation) where T : Object
    {
        GameObject? from = original as GameObject ?? (original as Component)?.gameObject;
        GameObject copy = from?.Copy?.Invoke() ?? throw new NotSupportedException($"Plugins cannot copy {original} yet");
        copy.transform.SetPositionAndRotation(position, rotation);
        return original is GameObject ? (T)(Object)copy : (T)(Object)copy.GetComponent(original.GetType())!;
    }

    public static T Instantiate<T>(T original) where T : Object => Instantiate(original, Vector3.zero, Quaternion.identity);

    /// <summary>There is only one scene, which stays.</summary>
    public static void DontDestroyOnLoad(Object target) { }

    /// <summary>Those that the server has of a type, as far as the bridge has objects for them.</summary>
    internal static Func<Type, IEnumerable<Component>> OfServer = _ => [];

    public static T[] FindObjectsOfType<T>() where T : Object => FindObjectsOfType<T>(false);

    /// <summary>What plugins have made, and the players, rooms, doors, pickups, generators and lockers.</summary>
    public static T[] FindObjectsOfType<T>(bool includeInactive) where T : Object =>
        [.. OfServer(typeof(T)).Concat(Scene.Everything).OfType<T>().Distinct()
            .Where(found => found && (includeInactive || found is not Component { Owner: { activeInHierarchy: false } }))];

    private static bool IsNull(Object? value) => value is null || value.Destroyed;

    public static bool operator ==(Object? x, Object? y) =>
        IsNull(x) || IsNull(y) ? IsNull(x) && IsNull(y) : ReferenceEquals(x, y);
    public static bool operator !=(Object? x, Object? y) => !(x == y);
    public static implicit operator bool(Object? exists) => !IsNull(exists);
    public override bool Equals(object? other) => ReferenceEquals(this, other);
    public override int GetHashCode() => _id;
    public override string ToString() => Destroyed ? "null" : $"{name} ({GetType().FullName})";
}

/// <summary>
/// Holds a place and components. One that a plugin makes exists only here, players see nothing of it.
/// That of a player, pickup, door or room follows the real one.
/// </summary>
public sealed class GameObject : Object
{
    private readonly List<Component> _components = [];

    public GameObject() : this("New Game Object") { }

    public GameObject(string name)
    {
        this.name = name;
        transform = new Transform();
        Attach(transform);
    }

    public GameObject(string name, params Type[] components) : this(name)
    {
        foreach (Type component in components)
            AddComponent(component);
    }

    /// <summary>Makes another one like it, for a prefab.</summary>
    internal Func<GameObject>? Copy { get; init; }

    public Transform transform { get; }
    public GameObject gameObject => this;
    public int layer { get; set; }
    public string tag { get; set; } = "Untagged";
    public bool CompareTag(string tag) => this.tag == tag;

    public bool activeSelf { get; private set; } = true;
    public bool activeInHierarchy => !Destroyed && activeSelf && (transform.parent is not { } above || above.gameObject.activeInHierarchy);

    public void SetActive(bool value)
    {
        if (Destroyed || activeSelf == value)
            return;
        activeSelf = value;
        TellActive();
    }

    /// <summary>Tells the behaviours here and below whether they are active now.</summary>
    internal void TellActive()
    {
        foreach (MonoBehaviour behaviour in _components.OfType<MonoBehaviour>().ToArray())
            behaviour.Follow();
        foreach (Transform child in transform.Children.ToArray())
            child.gameObject.TellActive();
    }

    internal void Attach(Component component)
    {
        component.Owner = this;
        _components.Add(component);
    }

    public T AddComponent<T>() where T : Component => (T)AddComponent(typeof(T))!;

    /// <summary>Null when the component may only be there once and is.</summary>
    public Component? AddComponent(Type componentType)
    {
        ObjectDisposedException.ThrowIf(Destroyed, this);
        // Those of the game cannot be made from here; what they do is up to the server.
        if (!typeof(MonoBehaviour).IsAssignableFrom(componentType) || componentType.IsAbstract || componentType.GetConstructor(Type.EmptyTypes) is null)
            throw new NotSupportedException($"A plugin cannot add a {componentType.Name}, only components of its own");
        if (componentType.IsDefined(typeof(DisallowMultipleComponent), true) && _components.Any(componentType.IsInstanceOfType))
            return null;
        var made = (MonoBehaviour)Activator.CreateInstance(componentType)!;
        Attach(made);
        made.Follow();
        return made;
    }

    internal void Remove(Component component)
    {
        if (_components.Remove(component))
            component.End();
    }

    internal void End()
    {
        if (Destroyed)
            return;
        foreach (Transform child in transform.Children.ToArray())
            child.gameObject.End();
        foreach (Component component in _components.ToArray())
            component.End();
        _components.Clear();
        transform.Leave();
        Destroyed = true;
    }

    public Component? GetComponent(Type type) => _components.Find(type.IsInstanceOfType);
    public T? GetComponent<T>() => _components.OfType<T>().FirstOrDefault();
    public bool TryGetComponent<T>([NotNullWhen(true)] out T? component) => (component = GetComponent<T>()) is not null;
    public bool TryGetComponent(Type type, [NotNullWhen(true)] out Component? component) => (component = GetComponent(type)) is not null;
    public T[] GetComponents<T>() => [.. _components.OfType<T>()];
    public Component[] GetComponents(Type type) => [.. _components.Where(type.IsInstanceOfType)];

    public T? GetComponentInParent<T>() => GetComponentInParent<T>(false);
    public T? GetComponentInParent<T>(bool includeInactive) => GetComponentsInParent<T>(includeInactive).FirstOrDefault();
    public T[] GetComponentsInParent<T>() => GetComponentsInParent<T>(false);
    public T[] GetComponentsInParent<T>(bool includeInactive)
    {
        List<T> found = [];
        for (Transform? at = transform; at is not null; at = at.parent)
            if (includeInactive || at.gameObject.activeInHierarchy)
                found.AddRange(at.gameObject.GetComponents<T>());
        return [.. found];
    }

    public T? GetComponentInChildren<T>() => GetComponentInChildren<T>(false);
    public T? GetComponentInChildren<T>(bool includeInactive) => GetComponentsInChildren<T>(includeInactive).FirstOrDefault();
    public T[] GetComponentsInChildren<T>() => GetComponentsInChildren<T>(false);
    public T[] GetComponentsInChildren<T>(bool includeInactive) => !includeInactive && !activeInHierarchy ? [] :
        [.. GetComponents<T>(), .. transform.Children.SelectMany(child => child.gameObject.GetComponentsInChildren<T>(includeInactive))];
}

public class Component : Object
{
    internal GameObject? Owner { get; set; }

    /// <summary>What on the server this stands for. Its object is only made when somebody asks for it.</summary>
    internal IPlace? Real { get; set; }

    public GameObject gameObject => Owner ?? Scene.Adopt(this);
    public Transform transform => gameObject.transform;
    public string tag { get => gameObject.tag; set => gameObject.tag = value; }
    public bool CompareTag(string tag) => gameObject.CompareTag(tag);

    internal virtual void End() => Destroyed = true;

    public Component? GetComponent(Type type) => gameObject.GetComponent(type);
    public T? GetComponent<T>() => gameObject.GetComponent<T>();
    public bool TryGetComponent<T>([NotNullWhen(true)] out T? component) => gameObject.TryGetComponent(out component);
    public bool TryGetComponent(Type type, [NotNullWhen(true)] out Component? component) => gameObject.TryGetComponent(type, out component);
    public T[] GetComponents<T>() => gameObject.GetComponents<T>();
    public Component[] GetComponents(Type type) => gameObject.GetComponents(type);
    public T? GetComponentInParent<T>() => GetComponentInParent<T>(false);
    public T? GetComponentInParent<T>(bool includeInactive) => gameObject.GetComponentInParent<T>(includeInactive);
    public T[] GetComponentsInParent<T>() => GetComponentsInParent<T>(false);
    public T[] GetComponentsInParent<T>(bool includeInactive) => gameObject.GetComponentsInParent<T>(includeInactive);
    public T? GetComponentInChildren<T>() => GetComponentInChildren<T>(false);
    public T? GetComponentInChildren<T>(bool includeInactive) => gameObject.GetComponentInChildren<T>(includeInactive);
    public T[] GetComponentsInChildren<T>() => GetComponentsInChildren<T>(false);
    public T[] GetComponentsInChildren<T>(bool includeInactive) => gameObject.GetComponentsInChildren<T>(includeInactive);
}

[AttributeUsage(AttributeTargets.Class)]
public sealed class DisallowMultipleComponent : Attribute;

[AttributeUsage(AttributeTargets.Field)]
public sealed class SerializeField : Attribute;

public class MissingComponentException : SystemException
{
    public MissingComponentException() { }
    public MissingComponentException(string message) : base(message) { }
    public MissingComponentException(string message, Exception innerException) : base(message, innerException) { }
}
