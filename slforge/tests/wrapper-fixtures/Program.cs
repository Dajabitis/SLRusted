using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using SLForge.Fixture.WireShapes;
using SLForge.SDK.Plugin;

static unsafe class Program
{
    // Independent wire vectors: 3 lists, [42, -7], [], [101].
    static readonly byte[] Nested =
    [
        3, 0, 0, 0, 2, 0, 0, 0, 42, 0, 0, 0, 249, 255, 255, 255,
        0, 0, 0, 0, 1, 0, 0, 0, 101, 0, 0, 0
    ];
    // Independent wire vector: max scalar, high-bit record field, [0, max].
    static readonly byte[] Unsigned =
    [
        255, 255, 255, 255, 0, 0, 0, 128, 2, 0, 0, 0, 0, 0, 0, 0, 255, 255, 255, 255
    ];
    static bool invalid;
    static bool pendingEvent;

    static int Main()
    {
        delegate* unmanaged[Cdecl]<IntPtr, ulong, byte*, int, uint, byte*, int, byte*, int, byte*, int, int*, int> call = &Call;
        delegate* unmanaged[Cdecl]<IntPtr, ulong, byte*, int, int*, int> drain = &Drain;
        SlForgeNative.Configure((IntPtr)call, (IntPtr)drain, IntPtr.Zero);
        try
        {
            using var wrapper = new WireShapesService();
            int received = 0;
            wrapper.Batch += values =>
            {
                if (values.SequenceEqual(new[] { false, true, true })) received++;
            };
            var result = wrapper.RoundTripAsync([new[] { 42, -7 }, [], new[] { 101 }]).GetAwaiter().GetResult();
            if (result.Count != 3 || !result[0].SequenceEqual(new[] { 42, -7 }) ||
                result[1].Count != 0 || !result[2].SequenceEqual(new[] { 101 }) || received != 1)
                throw new Exception("Nested round-trip or typed primitive event mismatch");
            var dto = wrapper.RowsAsync().GetAwaiter().GetResult().Single();
            if (!dto.WasEnabled || dto.Id != 99 ||
                !wrapper.ModesAsync().GetAwaiter().GetResult().SequenceEqual(new[] { SampleMode.Default, SampleMode.Advanced }))
                throw new Exception("DTO or typed enum collection mismatch");
            var counts = wrapper.UnsignedRoundTripAsync(
                uint.MaxValue, new UnsignedCounts(0x8000_0000u, [0u, uint.MaxValue]))
                .GetAwaiter().GetResult();
            if (counts.Count != 0x8000_0000u ||
                !counts.Samples.SequenceEqual(new uint[] { 0, uint.MaxValue }))
                throw new Exception("Unsigned values lost precision or changed wire width");

            invalid = true;
            try
            {
                _ = wrapper.RoundTripAsync([new[] { 42, -7 }, [], new[] { 101 }]);
                throw new Exception("Impossible wire length accepted");
            }
            catch (InvalidDataException) { }
            Console.WriteLine("PASS: generated C# uint codec retains zero, high bit and max");
            Console.WriteLine("PASS: generated C# codecs validated against independent wire vectors");
            return 0;
        }
        finally { SlForgeNative.Reset(); }
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    static int Call(IntPtr context, ulong request, byte* service, int serviceLen, uint version,
        byte* method, int methodLen, byte* args, int argsLen, byte* output, int outputLen, int* written)
    {
        if (version != 1 || Encoding.UTF8.GetString(new ReadOnlySpan<byte>(service, serviceLen)) != "test.slforge.exporter.wire-shapes")
            return 2;
        byte[] response;
        switch (Encoding.UTF8.GetString(new ReadOnlySpan<byte>(method, methodLen)))
        {
            case "round_trip":
                if (!new ReadOnlySpan<byte>(args, argsLen).SequenceEqual(Nested)) return 2;
                pendingEvent = !invalid;
                response = invalid ? [255, 255, 255, 255] : Nested;
                break;
            case "unsigned_round_trip":
                if (!new ReadOnlySpan<byte>(args, argsLen).SequenceEqual(Unsigned)) return 2;
                response = Unsigned[sizeof(uint)..]; // Echo the record only.
                break;
            case "rows":
                response = [1, 0, 0, 0, 1, 99, 0, 0, 0];
                break;
            case "modes":
                response = [2, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0];
                break;
            default:
                return 2;
        }
        if (outputLen < response.Length) return 2;
        response.CopyTo(new Span<byte>(output, outputLen));
        *written = response.Length;
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    static int Drain(IntPtr context, ulong request, byte* output, int outputLen, int* written)
    {
        if (!pendingEvent)
        {
            *written = 0;
            return 0;
        }
        pendingEvent = false;
        var packet = new AbiWriter();
        packet.UInt32(1);
        packet.String("test.slforge.exporter.wire-shapes");
        packet.UInt32(1);
        packet.String("batch");
        packet.UInt32(7);
        packet.UInt32(3);
        packet.Bool(false);
        packet.Bool(true);
        packet.Bool(true);
        var bytes = packet.ToArray();
        if (bytes.Length > outputLen) return 2;
        bytes.CopyTo(new Span<byte>(output, outputLen));
        *written = bytes.Length;
        return 0;
    }
}
