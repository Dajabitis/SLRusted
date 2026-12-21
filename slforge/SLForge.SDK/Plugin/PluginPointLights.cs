namespace SLForge.SDK.Plugin;

internal static partial class PluginObjectTracker
{
    // Do not store a light as a primitive or expand every existing tracker entry.
    static readonly HashSet<object> PointLightScopes = new(ReferenceEqualityComparer.Instance);
    static readonly Dictionary<PrivatePointLightNative, object> PointLights = new();

    internal static void BeginPointLightScope(object tag)
    {
        if (!SlForgeGame.HasPrivatePointLightApiV1) return;
        lock (Gate) PointLightScopes.Add(tag);
    }

    internal static bool HasPointLightScope()
    {
        var tag = SlForgeNative.SubscriptionTag;
        lock (Gate) return tag is not null && PointLightScopes.Contains(tag);
    }

    internal static bool TryTrackPointLight(PrivatePointLightNative id)
    {
        var tag = SlForgeNative.SubscriptionTag;
        lock (Gate)
        {
            if (tag is null || !PointLightScopes.Contains(tag)) return false;
            // World replacement already retired the old scene's visual objects.
            foreach (var old in PointLights.Keys.Where(old => old.Scene != id.Scene).ToArray())
                PointLights.Remove(old);
            return PointLights.TryAdd(id, tag);
        }
    }

    internal static bool OwnsPointLight(PrivatePointLightNative id)
    {
        var tag = SlForgeNative.SubscriptionTag;
        lock (Gate)
        {
            return tag is not null && PointLightScopes.Contains(tag) &&
                PointLights.TryGetValue(id, out var owner) && ReferenceEquals(tag, owner);
        }
    }

    internal static void UntrackPointLight(PrivatePointLightNative id)
    {
        lock (Gate) PointLights.Remove(id);
    }

    // Called with Gate held, after the native world retired the disconnected viewer.
    static void ForgetPointLightRecipientLocked(uint netId)
    {
        if (PointLights.Count == 0) return;
        foreach (var id in PointLights.Keys.Where(id => id.RecipientNetId == netId).ToArray())
            PointLights.Remove(id);
    }

    internal static void EndPointLightScope(object tag)
    {
        try { RetirePointLightScope(tag); }
        catch (Exception error) { Console.Error.WriteLine($"SLForge point light retirement: {error.Message}"); }
    }

    internal static void RetirePointLightScope(object tag)
    {
        PrivatePointLightNative[] owned;
        lock (Gate)
        {
            PointLightScopes.Remove(tag);
            owned = PointLights.Where(pair => ReferenceEquals(pair.Value, tag)).Select(pair => pair.Key).ToArray();
        }
        foreach (var id in owned)
        {
            SlForgeGame.RetireTrackedPointLight(id);
            UntrackPointLight(id);
        }
    }
}
