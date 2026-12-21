using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.SDK.Events;

namespace SLForge.InProcess;

[StructLayout(LayoutKind.Sequential)]
public struct NativeFirearmAdsV1
{
    public ulong Incarnation;
    public int Connection;
    public uint Net;
    public int Player;
    public int ItemType;
    public ushort Serial;
    public byte Aimed;
    public byte Reserved;

    internal readonly bool Valid =>
        Incarnation != 0 && Connection >= 0 && Net != 0 && Aimed <= 1 && Reserved == 0;
    internal readonly PlayerIncarnationIdentity Identity => new(Connection, Net, Player, Incarnation);
}

public static unsafe partial class EntryPoint
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostFirearmAdsChangedV1(NativeFirearmAdsV1* value)
    {
        try
        {
            if (value == null || !value->Valid) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).FirearmAdsChanged(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }
}

sealed unsafe partial class PluginManager
{
    internal void FirearmAdsChanged(NativeFirearmAdsV1 value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            FirearmAdsChangedEvent? args = null;
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.Instance.EventChannels.FirearmAdsChangedChannel.HasSubscribers) continue;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                        item.Instance.EventChannels.FirearmAdsChangedChannel.Publish(args ??=
                            new FirearmAdsChangedEvent(value.Identity, value.Serial, value.ItemType, value.Aimed != 0));
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} firearm ADS: {error}"); }
                finally { Measure(id, "firearm_ads_changed", started); }
            }
        }
        finally { dispatchDepth--; }
    }
}
