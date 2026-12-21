using System.Numerics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.SDK.Events;

namespace SLForge.InProcess;

[StructLayout(LayoutKind.Sequential)]
public struct NativeScp914ItemOutputV1
{
    public byte Kind;
    public byte Flags;
    public ushort Serial;
    public int ItemType;
    public uint NetId;
    public float X, Y, Z;
    public ushort Rounds;
    public ushort Reserved;

    internal readonly bool TryCopy(out Scp914ItemOutput output)
    {
        output = default;
        if (Reserved != 0) return false;
        switch ((Scp914ItemOutputKind)Kind)
        {
            case Scp914ItemOutputKind.WorldPickup when (Flags & ~3) == 0:
                output = new(Scp914ItemOutputKind.WorldPickup, ItemType, Serial, NetId,
                    (Flags & 1) != 0 ? new Vector3(X, Y, Z) : null,
                    (Flags & 2) != 0 ? Rounds : null, null);
                return true;
            case Scp914ItemOutputKind.InventoryItem when Flags == 0 && NetId == 0 && Rounds == 0:
                output = new(Scp914ItemOutputKind.InventoryItem, ItemType, Serial, null, null, null, null);
                return true;
            case Scp914ItemOutputKind.ReserveAmmo when Flags == 0 && NetId == 0 && Serial == 0:
                output = new(Scp914ItemOutputKind.ReserveAmmo, ItemType, null, null, null, null, Rounds);
                return true;
            default:
                return false;
        }
    }
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct NativeScp914ItemOutcomeV1
{
    // Defensive V1 bound; a larger report is rejected in full, never shortened.
    internal const uint MaxOutputs = 4096;
    public ulong Scene;
    public NativeScp914ItemOutputV1* Outputs;
    public uint Count;
    public uint RowSize;
    public int SourceItemType;
    public uint SourceNetId;
    public ushort SourceSerial;
    public byte SourceKind;
    public byte SourceWasHeld;
    public byte Setting;
    public byte Reserved0, Reserved1, Reserved2;

    internal readonly bool ValidHeader =>
        RowSize == sizeof(NativeScp914ItemOutputV1) && Count <= MaxOutputs
        && ((Count == 0) == (Outputs == null))
        && Setting <= (byte)Scp914ItemSetting.VeryFine
        && Reserved0 == 0 && Reserved1 == 0 && Reserved2 == 0
        && (SourceKind switch
        {
            (byte)Scp914ItemSourceKind.WorldPickup => SourceWasHeld == 0,
            (byte)Scp914ItemSourceKind.InventoryItem => SourceNetId == 0 && SourceWasHeld <= 1,
            _ => false,
        });

    // Called synchronously with a Rust-owned ptr/count pair. No pointer is stored in the event.
    internal readonly bool TryCopy(out Scp914ItemOutcomeEvent? outcome)
    {
        outcome = null;
        if (!ValidHeader) return false;
        var source = (Scp914ItemSourceKind)SourceKind == Scp914ItemSourceKind.WorldPickup
            ? new Scp914ItemSource(Scp914ItemSourceKind.WorldPickup, SourceItemType, SourceSerial, SourceNetId, null)
            : new Scp914ItemSource(Scp914ItemSourceKind.InventoryItem, SourceItemType, SourceSerial, null, SourceWasHeld != 0);
        var rows = new Scp914ItemOutput[(int)Count];
        for (int i = 0; i < rows.Length; i++)
            if (!Outputs[i].TryCopy(out rows[i])) return false;
        outcome = new Scp914ItemOutcomeEvent(Scene, (Scp914ItemSetting)Setting, source, rows);
        return true;
    }
}

public static unsafe partial class EntryPoint
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostScp914ItemOutcomeV1(NativeScp914ItemOutcomeV1* value)
    {
        try
        {
            if (value == null || !value->ValidHeader) return 1;
            return (manager ?? throw new InvalidOperationException("Host is not started")).Scp914ItemOutcome(*value);
        }
        catch (Exception) { return 2; }
    }
}

sealed unsafe partial class PluginManager
{
    internal int Scp914ItemOutcome(NativeScp914ItemOutcomeV1 value)
    {
        CheckThread();
        dispatchDepth++;
        try
        {
            Scp914ItemOutcomeEvent? args = null;
            foreach (var id in Ids)
            {
                var item = plugins[id];
                if (!item.Instance.EventChannels.Scp914ItemOutcomeChannel.HasSubscribers) continue;
                if (args is null && !value.TryCopy(out args)) return 1;
                var started = System.Diagnostics.Stopwatch.GetTimestamp();
                try
                {
                    using (new TagScope(item.GenerationTag))
                        item.Instance.EventChannels.Scp914ItemOutcomeChannel.Publish(args!);
                }
                catch (Exception error) { Console.Error.WriteLine($"Plugin {id} SCP-914 item outcome: {error}"); }
                finally { Measure(id, "scp914_item_outcome", started); }
            }
            return 0;
        }
        finally { dispatchDepth--; }
    }
}
