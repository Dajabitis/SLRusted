using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

namespace SLForge.InProcess;

[StructLayout(LayoutKind.Sequential)]
public struct NativeResurrectionIdentityV1
{
    public ulong Incarnation;
    public int Connection;
    public uint Net;
    public int Player;
    public uint Reserved;

    internal readonly bool Valid => Incarnation != 0 && Connection >= 0 && Net != 0 && Reserved == 0;
    internal readonly PlayerIncarnationIdentity Identity => new(Connection, Net, Player, Incarnation);
}

[StructLayout(LayoutKind.Sequential)]
public struct NativeScp049ResurrectionV1
{
    public NativeResurrectionIdentityV1 Doctor;
    public NativeResurrectionIdentityV1 Revived;
}

public static unsafe partial class EntryPoint
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostScp049ResurrectionCompletedV1(NativeScp049ResurrectionV1* value)
    {
        try
        {
            if (value == null || !value->Doctor.Valid || !value->Revived.Valid) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).Scp049ResurrectionCompleted(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }
}

sealed unsafe partial class PluginManager
{
    internal void Scp049ResurrectionCompleted(NativeScp049ResurrectionV1 value)
    {
        CheckThread();
        var args = new Scp049ResurrectionCompletedEvent(value.Doctor.Identity, value.Revived.Identity);
        dispatchDepth++;
        try
        {
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.Instance.EventChannels.Scp049ResurrectionCompletedChannel.HasSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                        item.Instance.EventChannels.Scp049ResurrectionCompletedChannel.Publish(args);
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} SCP-049 resurrection: {error}"); }
                finally { Measure(id, "scp049_resurrection_completed", started); }
            }
        }
        finally { dispatchDepth--; }
    }
}
