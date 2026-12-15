using System.Runtime.InteropServices;
using static SLForge.SDK.Native.GameInterop;

namespace SLForge.SDK.Native;

[StructLayout(LayoutKind.Sequential)]
internal readonly record struct PrivatePointLightNative
{
    internal readonly ulong Scene;
    internal readonly ulong Incarnation;
    internal readonly uint NetId;
    internal readonly uint RecipientNetId;

    internal PrivatePointLightNative(ulong scene, ulong incarnation, uint netId, uint recipientNetId) =>
        (Scene, Incarnation, NetId, RecipientNetId) = (scene, incarnation, netId, recipientNetId);
}

[StructLayout(LayoutKind.Sequential)]
internal struct PointLightStateNative
{
    internal float X, Y, Z, R, G, B, A, Intensity, Range;

    internal static PointLightStateNative From(PointLightSettings v) => new()
    {
        X = v.Position.X, Y = v.Position.Y, Z = v.Position.Z,
        R = v.Color.X, G = v.Color.Y, B = v.Color.Z, A = v.Color.W,
        Intensity = v.Intensity, Range = v.Range,
    };
}

// Independently versioned; not included in the mandatory ABI manifest.
[StructLayout(LayoutKind.Sequential)]
internal unsafe struct PrivatePointLightApiNative
{
    internal delegate* unmanaged[Cdecl]<IntPtr, EntityHandle, PointLightStateNative*, PrivatePointLightNative*, int> Spawn;
    internal delegate* unmanaged[Cdecl]<IntPtr, PrivatePointLightNative, PointLightStateNative*, int> Update;
    internal delegate* unmanaged[Cdecl]<IntPtr, PrivatePointLightNative, int> Retire;
}

public static unsafe partial class SlForgeGame
{
    static PrivatePointLightApiNative privatePointLightApi;
    static int privatePointLightReady;
    internal static bool HasPrivatePointLightApiV1 => Volatile.Read(ref privatePointLightReady) != 0;

    internal static void SetPrivatePointLightApi(PrivatePointLightApiNative api)
    {
        Ensure();
        if (HasPrivatePointLightApiV1 || api.Spawn == null || api.Update == null || api.Retire == null ||
            sizeof(PrivatePointLightNative) != 24 || sizeof(PointLightStateNative) != 36)
            throw new ArgumentException("Invalid PrivatePointLightApiV1", nameof(api));
        privatePointLightApi = api;
        Volatile.Write(ref privatePointLightReady, 1);
    }

    static void ResetPrivatePointLightApi()
    {
        Volatile.Write(ref privatePointLightReady, 0);
        privatePointLightApi = default;
    }

    internal static bool TrySpawnPrivatePointLight(EntityHandle recipient, PointLightSettings settings, out ClientPointLight light)
    {
        light = default;
        if (!HasPrivatePointLightApiV1 || !PluginObjectTracker.HasPointLightScope()) return false;
        Ensure();
        var state = PointLightStateNative.From(settings);
        PrivatePointLightNative id = default;
        if (!Accepted(privatePointLightApi.Spawn(Api.Ctx, recipient, &state, &id))) return false;
        if (id.NetId == 0 || id.RecipientNetId == 0 || id.Incarnation == 0) throw InvalidResult();
        if (!PluginObjectTracker.TryTrackPointLight(id))
        {
            RetireTrackedPointLight(id);
            return false;
        }
        light = new(id);
        return true;
    }

    internal static bool TryUpdatePrivatePointLight(PrivatePointLightNative id, PointLightSettings settings)
    {
        if (!HasPrivatePointLightApiV1 || !PluginObjectTracker.OwnsPointLight(id)) return false;
        Ensure();
        var state = PointLightStateNative.From(settings);
        return Accepted(privatePointLightApi.Update(Api.Ctx, id, &state));
    }

    internal static bool TryDestroyPrivatePointLight(PrivatePointLightNative id)
    {
        if (!HasPrivatePointLightApiV1 || !PluginObjectTracker.OwnsPointLight(id)) return false;
        if (!RetireTrackedPointLight(id)) return false;
        PluginObjectTracker.UntrackPointLight(id);
        return true;
    }

    // Only the tracker may sweep after the generation has been revoked. Native
    // retire still checks the exact scene, viewer network identity and toy prefab.
    internal static bool RetireTrackedPointLight(PrivatePointLightNative id)
    {
        if (!HasPrivatePointLightApiV1) return false;
        Ensure();
        return Accepted(privatePointLightApi.Retire(Api.Ctx, id));
    }
}
