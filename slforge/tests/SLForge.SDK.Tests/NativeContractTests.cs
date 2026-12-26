using System.Diagnostics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using SLForge.SDK;
using SLForge.SDK.Exceptions;
using SLForge.SDK.Native;

internal static unsafe partial class Program
{
    static void NativeContractTests()
    {
        CheckMissingSlots(PlayerTable(), SlForgeGame.SetPlayerApi, "player", 10);
        CheckMissingSlots(GameplayTable(), SlForgeGame.SetGameplayApi, "gameplay", 133);
        CheckMissingSlots(WorldTable(), SlForgeGame.SetWorldApi, "world", 15);
        Check(!SlForgeGame.HasPlayerApiV1 && !SlForgeGame.HasGameplayApiV1 && !SlForgeGame.HasWorldApiV1,
            "no incomplete table was published");

        VerifyTextProtocol();
    }

    private static void VerifyTextProtocol()
    {
        var api = GameplayTable();
        api.CustomItemGetState = &ItemTextFixture;
        api.CustomItemTypeOf = &ItemTextFixture;
        SlForgeGame.SetGameplayApi(api);
        try
        {
            CheckItemText();
        }
        finally
        {
            SlForgeGame.ResetGameplayApi();
        }
    }

    private static void CheckMissingSlots<T>(T table, Action<T> install, string extension, int slots)
        where T : unmanaged
    {
        var fields = typeof(T).GetFields();
        Check(fields.Length == slots && sizeof(T) == slots * IntPtr.Size, $"{extension} slot count");
        foreach (var field in fields)
        {
            // Erase one pointer on a copy of the real fixture, not a table of fake addresses.
            T copy = table;
            int offset = (int)Marshal.OffsetOf<T>(field.Name);
            MemoryMarshal.AsBytes(MemoryMarshal.CreateSpan(ref copy, 1)).Slice(offset, IntPtr.Size).Clear();
            var error = Expect<ArgumentException>(() => install(copy));
            string expected = $"Incomplete {extension} extension: missing {typeof(T).Name}.{field.Name}";
            Check(error.ParamName == "api" && error.Message.StartsWith(expected, StringComparison.Ordinal), expected);
        }
    }

    private static void CheckItemText()
    {
        Expect<EncoderFallbackException>(() => SlForgeGame.BroadcastText("\uD800"));
        Expect<DecoderFallbackException>(() => SlForgeGame.TryCustomItemGetState(1, 0, out _));
        Check(SlForgeGame.CustomItemIdBytes(new string('\u00e9', 64), "id").Length == 128, "identifier byte limit");
        var badId = Expect<ArgumentException>(() => SlForgeGame.CustomItemIdBytes(new string('\u00e9', 65), "id"));
        Check(badId.GetType() == typeof(ArgumentException) && badId.ParamName == "id", "invalid identifier");
        var longText = Expect<ArgumentOutOfRangeException>(() => SlForgeGame.BroadcastText(new string('\u00e9', 8193)));
        Check(longText.ParamName == "text", "broadcast limit counts bytes");

        Check(SlForgeGame.TryCustomItemGetState(0, 0, out var state) && state == "", "empty item state allowed");
        Check(!SlForgeGame.TryCustomItemTypeOf(0, 0, out var type) && type == "", "empty item ID not allowed");
        Check(!SlForgeGame.TryCustomItemGetState(1, 2, out state) && state == "", "stale during copy");
        ExpectReason(GameApiUnavailableReason.ContextRejected, () => SlForgeGame.TryCustomItemGetState(1, 1, out _));
        Expect<GameApiArgumentException>(() => SlForgeGame.TryCustomItemGetState(1, 3, out _));
        Check(Expect<GameApiCallException>(() => SlForgeGame.TryCustomItemGetState(1, 4, out _)).NativeStatus == 4,
            "item text is not the retrying list protocol");
        Check(Expect<GameApiCallException>(() => SlForgeGame.TryCustomItemGetState(2, 0, out _)).NativeStatus == 3,
            "invalid bytes written is a host failure, not an argument error");
        Check(Expect<GameApiCallException>(() => SlForgeGame.TryCustomItemTypeOf(3, 0, out _)).NativeStatus == 3,
            "type ID probe has a lower limit than state");
    }

    // Serial selects the reply shape; generation injects a status only on the second call.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int ItemTextFixture(IntPtr context, uint serial, ulong generation, byte* output, int capacity, int* count)
    {
        *count = serial switch { 0 => 0, 3 => 129, _ => 2 };
        if (output == null)
        {
            return 0;
        }

        if (serial == 2 || generation == 4)
        {
            *count = capacity + 1;
        }
        else if (capacity >= 2)
        {
            output[0] = 0xc3;
            output[1] = 0x28;
        }

        return (int)generation;
    }

    // Reuse this exact harness with either SDK DLL. Allocations include the same
    // managed fixture callbacks in both runs; this is not server throughput.
    private static int BenchNative()
    {
        SlForgeGame.SetApi(CreateTable());
        try
        {
            VerifyTextProtocol();
            Console.WriteLine($"PASS: {assertions} text protocol checks");
            SlForgeGame.SetPlayerApi(PlayerTable());
            SetGameplayTable();
            customStates[(1, 1)] = "ok";
            customStates[(2, 1)] = "";
            var handle = new EntityHandle((uint)ConnectionId, playerGeneration);
            MeasureNative("health", () => SlForgeGame.TryGetPlayerHealth(handle, out float hp) ? (int)hp : -1, 80);
            MeasureNative("nickname", () => SlForgeGame.ReadNickname(handle).Length, 4);
            MeasureNative("broadcast", () => SlForgeGame.BroadcastText("test").Length, 4);
            MeasureNative("item", () => SlForgeGame.TryCustomItemGetState(1, 1, out var text) ? text.Length : -1, 2);
            MeasureNative("empty", () => SlForgeGame.TryCustomItemGetState(2, 1, out var text) ? text.Length : -1, 0);
            return 0;
        }
        finally
        {
            SlForgeGame.Reset();
        }
    }

    private static void MeasureNative(string name, Func<int> read, int expected)
    {
        const int iterations = 50_000;
        Span<double> elapsed = stackalloc double[7];
        Span<long> allocated = stackalloc long[7];
        for (int i = 0; i < 10_000; i++) read();

        for (int round = 0; round < elapsed.Length; round++)
        {
            int sum = 0;
            long bytes = GC.GetAllocatedBytesForCurrentThread();
            long start = Stopwatch.GetTimestamp();
            for (int i = 0; i < iterations; i++) sum += read();
            elapsed[round] = (Stopwatch.GetTimestamp() - start) * 1e9 / Stopwatch.Frequency / iterations;
            allocated[round] = GC.GetAllocatedBytesForCurrentThread() - bytes;
            Check(sum == expected * iterations, name);
        }

        elapsed.Sort();
        allocated.Sort();
        Console.WriteLine(FormattableString.Invariant(
            $"NATIVE {name} median_ns={elapsed[3]:F2} bytes_per_op={allocated[3] / (double)iterations:F2}"));
    }
}
