namespace SLForge.SDK.Native;

public static unsafe partial class SlForgeGame
{
    private static GameplayApiNative gameplayApi;
    private static int gameplayApiReady;

    /// <summary>Indicates host support for gameplay operations, not permission to access live state.</summary>
    public static bool HasGameplayApiV1 => System.Threading.Volatile.Read(ref gameplayApiReady) != 0;

    internal static void SetGameplayApi(GameplayApiNative api)
    {
        Ensure();
        ValidateRequiredSlots(in api);
        gameplayApi = api;
        System.Threading.Volatile.Write(ref gameplayApiReady, 1);
    }

    internal static void ResetGameplayApi()
    {
        System.Threading.Volatile.Write(ref gameplayApiReady, 0);
        gameplayApi = default;
    }

    private static void EnsureGameplayApi()
    {
        Ensure();
        if (!HasGameplayApiV1)
        {
            throw new NotSupportedException("Host lacks SLForge gameplay extension V1");
        }
    }
}
