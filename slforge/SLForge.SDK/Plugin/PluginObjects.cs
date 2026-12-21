namespace SLForge.SDK.Plugin;

/// <summary>
/// Tracks objects spawned through the SDK during a plugin generation (pickups,
/// primitive toys, private visuals) under the ambient generation tag the host
/// stamps around callbacks. On unload the host sweeps them so a forgotten
/// Destroy cannot leak effects into later generations. Spawns outside any
/// tagged callback (tag null) are not tracked and stay manual.
/// </summary>
internal static partial class PluginObjectTracker
{
    enum OwnedKind { Pickup, PrimitiveToy, PrivateVisual }

    sealed record Entry(object Tag, OwnedKind Kind, EntityHandle Handle, PrivateVisualNative Visual);

    static readonly object Gate = new();
    static readonly List<Entry> Entries = new();
    // Weak tombstones: a dead tag can only be presented by a live holder, so
    // collected entries are pruned lazily and never pin a generation.
    static readonly List<WeakReference<object>> RetiredTags = new();

    static bool IsRetiredLocked(object tag)
    {
        RetiredTags.RemoveAll(w => !w.TryGetTarget(out _));
        return RetiredTags.Any(w => w.TryGetTarget(out var retired) && ReferenceEquals(retired, tag));
    }

    static void Track(OwnedKind kind, EntityHandle handle, PrivateVisualNative visual = default)
    {
        var tag = SlForgeNative.SubscriptionTag;
        if (tag is null) return;
        bool retired;
        lock (Gate)
        {
            retired = IsRetiredLocked(tag);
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
            Destroy(kind, handle, visual);
        }
        catch (Exception) { }
    }

    private static void Destroy(OwnedKind kind, EntityHandle handle, PrivateVisualNative visual)
    {
        switch (kind)
        {
            case OwnedKind.Pickup: SlForgeGame.DestroyPickup(handle); break;
            case OwnedKind.PrimitiveToy: SlForgeGame.DestroyToy(handle); break;
            case OwnedKind.PrivateVisual: SlForgeGame.DestroyPrivatePrimitive(visual); break;
        }
    }

    internal static void UntrackPickup(EntityHandle handle) => Untrack(OwnedKind.Pickup, handle, default);
    internal static void UntrackPrimitiveToy(EntityHandle handle) => Untrack(OwnedKind.PrimitiveToy, handle, default);
    internal static void UntrackPrivateVisual(PrivateVisualNative visual) => Untrack(OwnedKind.PrivateVisual, default, visual);

    internal static void ForgetRecipient(uint netId)
    {
        lock (Gate)
        {
            Entries.RemoveAll(e => e.Kind == OwnedKind.PrivateVisual && e.Visual.RecipientNetId == netId);
            ForgetPointLightRecipientLocked(netId);
        }
    }

    static void Untrack(OwnedKind kind, EntityHandle handle, PrivateVisualNative visual)
    {
        lock (Gate)
            Entries.RemoveAll(e => e.Kind == kind && (kind == OwnedKind.PrivateVisual ? e.Visual.Equals(visual) : e.Handle == handle));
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
            RetiredTags.RemoveAll(w => !w.TryGetTarget(out _));
            RetiredTags.Add(new WeakReference<object>(tag));
            mine = Entries.Where(e => ReferenceEquals(e.Tag, tag)).ToArray();
            Entries.RemoveAll(e => ReferenceEquals(e.Tag, tag));
        }
        foreach (var entry in mine)
            DestroyOne(entry.Kind, entry.Handle, entry.Visual);
        return mine.Length;
    }

    internal static void RetireTagged(object tag)
    {
        Entry[] mine;
        lock (Gate)
        {
            if (!IsRetiredLocked(tag)) RetiredTags.Add(new WeakReference<object>(tag));
            mine = Entries.Where(e => ReferenceEquals(e.Tag, tag)).ToArray();
        }
        foreach (Entry entry in mine)
        {
            // Stale identities are gone already. Context rejection throws and retains the entry.
            Destroy(entry.Kind, entry.Handle, entry.Visual);
            lock (Gate) Entries.Remove(entry);
        }
    }

    internal static int CountForTests
    {
        get { lock (Gate) return Entries.Count; }
    }
}
