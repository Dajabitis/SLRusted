using System.Collections;

namespace UnityEngine;

/// <summary>Where something of the server is.</summary>
internal interface IPlace
{
    /// <summary>The same for every object that stands for the same thing; 0 when there is no such number.</summary>
    uint Id { get; }
    string Name { get; }
    bool Exists { get; }
    Vector3 Position { get; set; }
    Quaternion Rotation { get; set; }
    Vector3 Scale { get; set; }

    /// <summary>Gives a new object the components that belong to it.</summary>
    void Fill(GameObject owner) { }

    /// <summary>Takes it from the server.</summary>
    void Destroy() => throw new NotSupportedException($"Plugins cannot destroy a {Name}");
}

/// <summary>
/// Sizes in the world are multiplied axis by axis, so a child that is turned inside a stretched parent
/// is not slanted as in Unity.
/// </summary>
public class Transform : Component, IEnumerable
{
    private Vector3 _position, _scale = Vector3.one;
    private Quaternion _rotation = Quaternion.identity;
    private Transform? _parent;

    internal Transform() { }

    internal List<Transform> Children { get; } = [];

    public Vector3 localPosition
    {
        get => Real?.Position ?? _position;
        set
        {
            if (Real is { } real)
                real.Position = value;
            else
                _position = value;
        }
    }

    public Quaternion localRotation
    {
        get => Real?.Rotation ?? _rotation;
        set
        {
            if (Real is { } real)
                real.Rotation = value;
            else
                _rotation = value;
        }
    }

    public Vector3 localScale
    {
        get => Real?.Scale ?? _scale;
        set
        {
            if (Real is { } real)
                real.Scale = value;
            else
                _scale = value;
        }
    }

    public Vector3 position
    {
        get => _parent is { } above ? above.TransformPoint(localPosition) : localPosition;
        set => localPosition = _parent is { } above ? above.InverseTransformPoint(value) : value;
    }

    public Quaternion rotation
    {
        get => _parent is { } above ? above.rotation * localRotation : localRotation;
        set => localRotation = _parent is { } above ? Quaternion.Inverse(above.rotation) * value : value;
    }

    public Vector3 lossyScale => _parent is { } above ? Vector3.Scale(above.lossyScale, localScale) : localScale;
    public Vector3 eulerAngles { get => rotation.eulerAngles; set => rotation = Quaternion.Euler(value); }
    public Vector3 localEulerAngles { get => localRotation.eulerAngles; set => localRotation = Quaternion.Euler(value); }
    public Vector3 forward { get => rotation * Vector3.forward; set => rotation = Quaternion.LookRotation(value); }
    public Vector3 up { get => rotation * Vector3.up; set => rotation = Quaternion.FromToRotation(Vector3.up, value); }
    public Vector3 right { get => rotation * Vector3.right; set => rotation = Quaternion.FromToRotation(Vector3.right, value); }

    public Transform? parent { get => _parent; set => SetParent(value); }
    public Transform root => _parent is { } above ? above.root : this;
    public int childCount => Children.Count;
    public Transform GetChild(int index) => Children[index];
    public IEnumerator GetEnumerator() => Children.ToArray().GetEnumerator();

    public bool IsChildOf(Transform parent) => ReferenceEquals(this, parent) || (_parent?.IsChildOf(parent) ?? false);

    public void SetParent(Transform? p) => SetParent(p, true);

    /// <param name="worldPositionStays">Otherwise its place counts from the new parent.</param>
    public void SetParent(Transform? parent, bool worldPositionStays)
    {
        if (ReferenceEquals(parent, _parent) || Destroyed)
            return;
        if (Real is not null)
            throw new NotSupportedException("What is on the server cannot be moved under another object");
        if (parent is { Destroyed: true })
            parent = null;
        if (parent?.IsChildOf(this) == true)
            throw new ArgumentException("An object cannot be under itself", nameof(parent));
        var (at, turn, size) = (position, rotation, lossyScale);
        Leave();
        _parent = parent;
        parent?.Children.Add(this);
        if (worldPositionStays)
        {
            (position, rotation) = (at, turn);
            localScale = parent is null ? size : Divide(size, parent.lossyScale);
        }
        gameObject.TellActive();
    }

    internal void Leave()
    {
        _parent?.Children.Remove(this);
        _parent = null;
    }

    public void DetachChildren()
    {
        foreach (Transform child in Children.ToArray())
            child.SetParent(null);
    }

    /// <param name="n">A name, or a path such as <c>Body/Head</c>.</param>
    public Transform? Find(string n)
    {
        Transform? at = this;
        foreach (string step in n.Split('/'))
            at = at?.Children.Find(child => child.name == step);
        return at;
    }

    public void SetPositionAndRotation(Vector3 position, Quaternion rotation) => (this.position, this.rotation) = (position, rotation);
    public void SetLocalPositionAndRotation(Vector3 localPosition, Quaternion localRotation) =>
        (this.localPosition, this.localRotation) = (localPosition, localRotation);

    /// <summary>Along its own axes.</summary>
    public void Translate(Vector3 translation) => position += rotation * translation;
    public void Translate(float x, float y, float z) => Translate(new Vector3(x, y, z));
    /// <summary>Around its own axes.</summary>
    public void Rotate(Vector3 eulers) => localRotation *= Quaternion.Euler(eulers);
    public void Rotate(float xAngle, float yAngle, float zAngle) => Rotate(new Vector3(xAngle, yAngle, zAngle));
    public void LookAt(Vector3 worldPosition) => rotation = Quaternion.LookRotation(worldPosition - position);
    public void LookAt(Transform target) => LookAt(target.position);

    public Vector3 TransformPoint(Vector3 position) => this.position + rotation * Vector3.Scale(lossyScale, position);
    public Vector3 InverseTransformPoint(Vector3 position) =>
        Divide(Quaternion.Inverse(rotation) * (position - this.position), lossyScale);
    public Vector3 TransformDirection(Vector3 direction) => rotation * direction;
    public Vector3 InverseTransformDirection(Vector3 direction) => Quaternion.Inverse(rotation) * direction;

    // As in Unity, nothing comes back from a size of zero.
    private static Vector3 Divide(Vector3 a, Vector3 b) => new(b.x == 0 ? 0 : a.x / b.x, b.y == 0 ? 0 : a.y / b.y, b.z == 0 ? 0 : a.z / b.z);
}
