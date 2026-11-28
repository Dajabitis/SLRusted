using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace SLForge.InProcess;

[StructLayout(LayoutKind.Sequential)]
public struct ProbeResult
{
    public int Size;
    public int ProcessId;
    public long NativeValue;
}

[StructLayout(LayoutKind.Sequential)]
public struct BenchmarkResult
{
    public int Size;
    public int Iterations;
    public long ElapsedTicks;
    public long Frequency;
    public long AllocatedBytes;
    public long LastValue;
}

[StructLayout(LayoutKind.Sequential)]
public struct DamageProbe
{
    public int Size;
    public int Victim;
    public float Damage;
    public int Cancelled;
}

public static unsafe class EntryPoint
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int AbiVersion() => 1;

    // This fixture only touches a borrowed event and a separate native counter.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int Damage(DamageProbe* incoming, delegate* unmanaged[Cdecl]<long, long*, int> add)
    {
        try
        {
            if (incoming == null || incoming->Size != sizeof(DamageProbe) || add == null) return 1;
            var value = *incoming;
            if (value.Victim == -1) throw new InvalidOperationException("Fixture exception");
            long ignored = 0;
            if (add(1, &ignored) != 0) return 3;
            value.Damage *= 0.5f;
            if (value.Victim == 42) value.Cancelled = 1;
            *incoming = value;
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static long Identity(long value) => value;

    [MethodImpl(MethodImplOptions.NoInlining)]
    static long ManagedIdentity(long value) => value;

    // Measures calls inside a single managed invocation; mode 0 is managed-to-managed,
    // mode 1 invokes the supplied native callback on each iteration.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int Benchmark(int mode, int iterations, delegate* unmanaged[Cdecl]<long, long*, int> add, BenchmarkResult* result)
    {
        try
        {
            if (result == null || result->Size != sizeof(BenchmarkResult) || iterations <= 0 || (mode != 0 && mode != 1) || (mode == 1 && add == null)) return 1;
            long value = 0;
            var allocated = GC.GetAllocatedBytesForCurrentThread();
            var start = System.Diagnostics.Stopwatch.GetTimestamp();
            for (var i = 0; i < iterations; i++)
            {
                if (mode == 0) value = ManagedIdentity(i);
                else if (add(0, &value) != 0) return 3;
            }
            result->ElapsedTicks = System.Diagnostics.Stopwatch.GetTimestamp() - start;
            result->AllocatedBytes = GC.GetAllocatedBytesForCurrentThread() - allocated;
            result->Frequency = System.Diagnostics.Stopwatch.Frequency;
            result->Iterations = iterations;
            result->LastValue = value;
            return 0;
        }
        catch (Exception) { return 2; }
    }

    // All data is borrowed only for this synchronous call. Exceptions never cross the ABI.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int Probe(delegate* unmanaged[Cdecl]<long, long*, int> add, long amount, ProbeResult* result)
    {
        try
        {
            if (add == null || result == null || result->Size != sizeof(ProbeResult)) return 1;
            long value = 0;
            var status = add(amount, &value);
            if (status != 0) return status;
            result->ProcessId = Environment.ProcessId;
            result->NativeValue = value;
            return 0;
        }
        catch (Exception)
        {
            return 2;
        }
    }
}
