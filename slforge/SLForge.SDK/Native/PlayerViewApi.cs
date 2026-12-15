using System.Numerics;
using System.Runtime.InteropServices;
using System.Threading;

namespace SLForge.SDK.Native;

[StructLayout(LayoutKind.Sequential)]
internal struct PlayerViewPositionNative
{
    public float X, Y, Z;
}

[StructLayout(LayoutKind.Sequential)]
internal unsafe struct PlayerViewApiNative
{
    public delegate* unmanaged[Cdecl]<IntPtr, EntityHandle, PlayerViewPositionNative*, int> EffectivePosition;
}

public static unsafe partial class SlForgeGame
{
    static PlayerViewApiNative playerViewApi;
    static int playerViewApiReady;

    internal static bool HasPlayerViewApiV1 => Volatile.Read(ref playerViewApiReady) != 0;

    internal static void SetPlayerViewApi(PlayerViewApiNative api)
    {
        Ensure();
        if (HasPlayerViewApiV1 || api.EffectivePosition == null ||
            sizeof(PlayerViewPositionNative) != 12 || sizeof(PlayerViewApiNative) != IntPtr.Size)
        {
            throw new ArgumentException("Invalid optional player view API", nameof(api));
        }
        playerViewApi = api;
        Volatile.Write(ref playerViewApiReady, 1);
    }

    static void ResetPlayerViewApi()
    {
        Volatile.Write(ref playerViewApiReady, 0);
        playerViewApi = default;
    }

    internal static bool TryReadEffectiveViewPosition(EntityHandle player, out Vector3 position)
    {
        position = default;
        if (!HasPlayerViewApiV1) return false;
        Ensure();
        PlayerViewPositionNative value = default;
        if (!GameInterop.Accepted(playerViewApi.EffectivePosition(Api.Ctx, player, &value))) return false;
        position = new Vector3(value.X, value.Y, value.Z);
        return true;
    }
}
