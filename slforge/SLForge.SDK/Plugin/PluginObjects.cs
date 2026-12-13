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

    static void Track(OwnedKind kind, EntityHandle handle, PrivateVisualNative visual = default)
    {
        var tag = SlForgeNative.SubscriptionTag;
        if (tag is null) return;
        lock (Gate) Entries.Add(new Entry(tag, kind, handle, visual));
    }

    internal static void TrackPickup(EntityHandle handle) => Track(OwnedKind.Pickup, handle);
    internal static void TrackPrimitiveToy(EntityHandle handle) => Track(OwnedKind.PrimitiveToy, handle);
    internal static void TrackPrivateVisual(EntityHandle owner, PrivateVisualNative visual) =>
        Track(OwnedKind.PrivateVisual, owner, visual);

    /// <summary>Destroys every tracked object of this generation. Returns how many were removed.</summary>
    internal static int DestroyTagged(object tag)
    {
        Entry[] mine;
        lock (Gate)
        {
            mine = Entries.Where(e => ReferenceEquals(e.Tag, tag)).ToArray();
            Entries.RemoveAll(e => ReferenceEquals(e.Tag, tag));
        }
        foreach (var entry in mine)
        {
            try
            {
                switch (entry.Kind)
                {
                    case OwnedKind.Pickup: SlForgeGame.DestroyPickup(entry.Handle); break;
                    case OwnedKind.PrimitiveToy: SlForgeGame.DestroyToy(entry.Handle); break;
                    case OwnedKind.PrivateVisual: SlForgeGame.DestroyPrivatePrimitive(entry.Visual); break;
                }
            }
            catch (Exception) { /* generation is dying; a failed destroy must not block unload */ }
        }
        return mine.Length;
    }

    internal static int CountForTests
    {
        get { lock (Gate) return Entries.Count; }
    }
}
