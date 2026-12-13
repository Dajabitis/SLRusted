namespace SLForge.SDK.Plugin;

/// <summary>
/// Tracks objects spawned through the SDK during a plugin generation (pickups,
/// primitive toys, private visuals) under the ambient generation tag the host
/// stamps around callbacks. On unload the host sweeps them so a forgotten
/// Destroy cannot leak effects into later generations. Spawns outside any
/// tagged callback (tag null) are not tracked and stay manual.
/// </summary>
internal static class PluginObjectTracker
{
    enum OwnedKind { Pickup, PrimitiveToy, PrivateVisual }

    sealed record Entry(object Tag, OwnedKind Kind, EntityHandle Handle, PrivateVisualNative Visual);

    static readonly object Gate = new();
    static readonly List<Entry> Entries = new();
    static readonly HashSet<object> RetiredTags = new(ReferenceEqualityComparer.Instance);

    static void Track(OwnedKind kind, EntityHandle handle, PrivateVisualNative visual = default)
    {
        var tag = SlForgeNative.SubscriptionTag;
        if (tag is null) return;
        bool retired;
        lock (Gate)
        {
            retired = RetiredTags.Contains(tag);
            if (!retired) Entries.Add(new Entry(tag, kind, handle, visual));
        }
        // Spawned from a continuation that outlived its generation: destroy now
        // instead of leaking under a dead tag.
        if (retired) DestroyOne(kind, handle, visual);
    }

    static void DestroyOne(OwnedKind kind, EntityHandle handle, PrivateVisualNative visual)
    {
        try
        {
            switch (kind)
            {
                case OwnedKind.Pickup: SlForgeGame.DestroyPickup(handle); break;
                case OwnedKind.PrimitiveToy: SlForgeGame.DestroyToy(handle); break;
                case OwnedKind.PrivateVisual: SlForgeGame.DestroyPrivatePrimitive(visual); break;
            }
        }
        catch (Exception) { }
    }

    internal static void UntrackPickup(EntityHandle handle) => Untrack(OwnedKind.Pickup, handle, default);
    internal static void UntrackPrimitiveToy(EntityHandle handle) => Untrack(OwnedKind.PrimitiveToy, handle, default);
    internal static void UntrackPrivateVisual(PrivateVisualNative visual) => Untrack(OwnedKind.PrivateVisual, default, visual);

    static void Untrack(OwnedKind kind, EntityHandle handle, PrivateVisualNative visual)
    {
        lock (Gate)
            Entries.RemoveAll(e => e.Kind == kind && e.Handle == handle && e.Visual.Equals(visual));
    }

    internal static void TrackPickup(EntityHandle handle) => Track(OwnedKind.Pickup, handle);
    internal static void TrackPrimitiveToy(EntityHandle handle) => Track(OwnedKind.PrimitiveToy, handle);
    internal static void TrackPrivateVisual(EntityHandle owner, PrivateVisualNative visual) =>
        Track(OwnedKind.PrivateVisual, owner, visual);

    /// <summary>Destroys every tracked object of this generation and tombstones the
    /// tag so late spawns from retained continuations are destroyed immediately.</summary>
    internal static int DestroyTagged(object tag)
    {
        Entry[] mine;
        lock (Gate)
        {
            RetiredTags.Add(tag);
            mine = Entries.Where(e => ReferenceEquals(e.Tag, tag)).ToArray();
            Entries.RemoveAll(e => ReferenceEquals(e.Tag, tag));
        }
        foreach (var entry in mine)
            DestroyOne(entry.Kind, entry.Handle, entry.Visual);
        return mine.Length;
    }

    internal static int CountForTests
    {
        get { lock (Gate) return Entries.Count; }
    }
}
