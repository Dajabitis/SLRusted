using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int UnloadGamePlugin(nint token, byte* idUtf8, nuint idBytes) =>
        ChangeGamePlugin(token, idUtf8, idBytes, reload: false);

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int ReloadGamePlugin(nint token, byte* idUtf8, nuint idBytes) =>
        ChangeGamePlugin(token, idUtf8, idBytes, reload: true);

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int LoadGamePlugin(nint token, byte* name, nuint length)
    {
        string? request = ReadOperatorName(name, length);
        if (request is null) return (int)PluginLifecycleResult.InvalidPluginId;
        try
        {
            var status = ManagedEventOwner.EnterPluginLifecycle(token, out var owner, out _);
            if (status != GameOwnerStatus.Ok) return (int)status;
            try { owner!.LoadConfiguredPackage(request); }
            finally { owner!.Exit(); }
            return (int)PluginLifecycleResult.Ok;
        }
        catch (Exception error)
        {
            LogError("operator load", error);
            return (int)PluginLifecycleResult.FailedOrIncomplete;
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int DescribeGamePlugins(nint token, byte* name, nuint length,
        byte* output, nuint capacity, nuint* written)
    {
        if (written == null || output == null || capacity is 0 or > 65536) return (int)GameOwnerStatus.InvalidOutput;
        *written = 0;
        string? request = length == 0 ? null : ReadOperatorName(name, length);
        if (length != 0 && request is null) return (int)GameOwnerStatus.InvalidOutput;
        try
        {
            var status = ManagedEventOwner.EnterPluginLifecycle(token, out var owner, out var host);
            if (status != GameOwnerStatus.Ok) return (int)status;
            try
            {
                using var roster = host!.Plugins.EnterCallbacks();
                var text = new StringBuilder();
                for (int i = 0; i < roster.Count; i++)
                {
                    var active = roster[i].Owner;
                    if (request is not null && request != active.Id) continue;
                    text.Append(active.Id).Append(" generation=").Append(active.Number).Append('\n');
                    if (request is not null)
                        text.Append("dependencies=").AppendJoin(',', active.RequiredIds).Append('\n');
                }
                if (text.Length == 0)
                {
                    if (request is not null) return (int)PluginLifecycleResult.NotActive;
                    text.AppendLine("No active plugins.");
                }
                string value = text.ToString();
                if (WireText.StrictUtf8.GetByteCount(value) > (int)capacity)
                    return (int)GameOwnerStatus.InvalidOutput;
                *written = (nuint)WireText.StrictUtf8.GetBytes(value, new Span<byte>(output, (int)capacity));
                return (int)GameOwnerStatus.Ok;
            }
            finally { owner!.Exit(); }
        }
        catch (Exception error)
        {
            LogError("operator roster", error);
            return (int)GameOwnerStatus.InternalError;
        }
    }

    private static string? ReadOperatorName(byte* name, nuint length)
    {
        if (name == null || length is 0 or > 128) return null;
        try
        {
            string value = WireText.StrictUtf8.GetString(new ReadOnlySpan<byte>(name, (int)length));
            return value is "." or ".." || value.Any(c => char.IsWhiteSpace(c) || char.IsControl(c) || c is '/' or '\\')
                ? null : value;
        }
        catch (DecoderFallbackException) { return null; }
    }

    private static int ChangeGamePlugin(nint token, byte* idUtf8, nuint idBytes, bool reload)
    {
        if (idUtf8 == null || idBytes is 0 or > 128) return (int)PluginLifecycleResult.InvalidPluginId;
        return (int)PluginLifecycle.ChangeActivePlugin(token, new ReadOnlySpan<byte>(idUtf8, (int)idBytes), reload);
    }
}
