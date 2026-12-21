using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int UnloadGamePlugin(nint token, byte* idUtf8, nuint idBytes) =>
        ChangeGamePlugin(token, idUtf8, idBytes, reload: false);

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int ReloadGamePlugin(nint token, byte* idUtf8, nuint idBytes) =>
        ChangeGamePlugin(token, idUtf8, idBytes, reload: true);

    private static int ChangeGamePlugin(nint token, byte* idUtf8, nuint idBytes, bool reload)
    {
        if (idUtf8 == null || idBytes is 0 or > 128) return (int)PluginLifecycleResult.InvalidPluginId;
        return (int)PluginLifecycle.ChangeActivePlugin(token, new ReadOnlySpan<byte>(idUtf8, (int)idBytes), reload);
    }
}
