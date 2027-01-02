namespace UnityEngine;

/// <summary>Runs the objects: the bridge calls <see cref="Update"/> once a frame.</summary>
internal static class Scene
{
    /// <summary><c>Time.maximumDeltaTime</c>: what a long frame leaves out of the fixed updates.</summary>
    private const float LongestFrame = 1f / 3;

    private static readonly List<MonoBehaviour> Running = [];
    /// <summary>The objects of players, pickups and doors, by their number.</summary>
    private static readonly Dictionary<uint, GameObject> Known = [];
    private static readonly List<(Object What, float At)> Leaving = [];
    private static float _untilFixed;

    internal static void Add(MonoBehaviour behaviour) => Running.Add(behaviour);
    internal static IEnumerable<Component> Everything => Running;
    internal static void DestroyLater(Object what, float seconds) => Leaving.Add((what, Time.time + Mathf.Max(seconds, 0)));

    /// <summary>The object of a component that the server made. Objects for the same thing share one.</summary>
    internal static GameObject Adopt(Component component)
    {
        IPlace? place = component.Real;
        GameObject? owner = null;
        if (place is { Id: not 0 })
            Known.TryGetValue(place.Id, out owner);
        if (owner is null or { Destroyed: true })
        {
            owner = new GameObject(place?.Name ?? (component.name.Length > 0 ? component.name : component.GetType().Name));
            owner.transform.Real = place;
            if (place is { Id: not 0 })
                Known[place.Id] = owner;
            place?.Fill(owner);
        }
        if (component.Owner is null)
            owner.Attach(component);
        return owner;
    }

    internal static void Update()
    {
        float frame = Time.deltaTime;
        Each(behaviour => behaviour.Begin());
        _untilFixed += Mathf.Min(frame, LongestFrame);
        while (_untilFixed >= Time.fixedDeltaTime)
        {
            _untilFixed -= Time.fixedDeltaTime;
            Time.deltaTime = Time.fixedDeltaTime;
            Each(behaviour => behaviour.Call(Message.FixedUpdate));
            Each(behaviour => behaviour.Continue(Moment.Fixed));
            Time.deltaTime = frame;
        }
        Each(behaviour => behaviour.Call(Message.Update));
        Each(behaviour => behaviour.Continue(Moment.Update));
        Each(behaviour => behaviour.Call(Message.LateUpdate));
        Each(behaviour => behaviour.Continue(Moment.End));

        foreach (var (what, _) in Leaving.Where(one => one.At <= Time.time).ToArray())
            Object.DestroyImmediate(what);
        Leaving.RemoveAll(one => one.What.Destroyed || one.At <= Time.time);
        foreach (var (id, gone) in Known.Where(known => known.Value is { Destroyed: true } or { transform.Real.Exists: false }).ToArray())
        {
            Known.Remove(id);
            gone.End();
        }
        Running.RemoveAll(behaviour => behaviour.Destroyed);
    }

    private static void Each(Action<MonoBehaviour> action)
    {
        // Those that come meanwhile have their turn in the next frame.
        int count = Running.Count;
        for (int i = 0; i < count; i++)
            if (!Running[i].Destroyed)
                action(Running[i]);
    }

    /// <summary>Ends every object, when the plugins go.</summary>
    internal static void Clear()
    {
        foreach (MonoBehaviour behaviour in Running.ToArray())
            Object.DestroyImmediate(behaviour);
        foreach (GameObject known in Known.Values)
            known.End();
        Running.Clear();
        Known.Clear();
        Leaving.Clear();
        MonoBehaviour.Forget();
        Application.Forget();
        Debug.Forget();
        _untilFixed = 0;
    }
}
