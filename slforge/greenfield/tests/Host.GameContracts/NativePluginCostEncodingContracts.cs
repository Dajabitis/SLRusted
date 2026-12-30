using System.Diagnostics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe class NativePluginCostEncodingContracts
{
    private const nuint CostToken = 8123;
    private const string AdsOperation = "firearm_ads_changed";

    [ThreadStatic]
    private static Capture? capture;

    internal static void Run()
    {
        if (capture is not null) throw new InvalidOperationException("The fake cost sink is already active.");
        var state = new Capture();
        var cost = new NativePluginCost();
        capture = state;
        try
        {
            RequireUnavailable(cost, state, "unbound");
            Require(cost.Bind(0, &RecordCost) == GameOwnerStatus.InvalidOutput, "A zero cost token was accepted.");
            Require(cost.Bind(CostToken, null) == GameOwnerStatus.InvalidOutput, "A null sink was accepted.");
            Require(cost.Bind(CostToken, &RecordCost) == GameOwnerStatus.Ok, "The fake sink was not bound.");
            Require(cost.Bind(CostToken, &RecordUnexpectedReplacement) == GameOwnerStatus.AlreadyBound,
                "A duplicate binding replaced the sink at the same token.");
            Require(cost.Bind(CostToken + 1, &RecordUnexpectedReplacement) == GameOwnerStatus.AlreadyBound,
                "A duplicate binding replaced the token or sink.");
            Require(state.Rows.Count == 0 && state.ReplacementCalls == 0 && state.Failure is null,
                "Binding itself invoked a cost sink.");

            CheckBytes(cost, state, "plugin", AdsOperation, "plugin"u8, "firearm_ads_changed"u8);
            string nonLiteral = new string(AdsOperation.ToCharArray());
            Require(!ReferenceEquals(AdsOperation, nonLiteral), "The generic same-text control aliases the literal.");
            CheckBytes(cost, state, "plugin", nonLiteral, "plugin"u8, "firearm_ads_changed"u8);

            string utf8Boundary = new string('\u00e9', 64);
            byte[] expectedBoundary = new byte[128];
            for (int i = 0; i < expectedBoundary.Length; i += 2)
            {
                expectedBoundary[i] = 0xc3;
                expectedBoundary[i + 1] = 0xa9;
            }

            CheckBytes(cost, state, utf8Boundary, AdsOperation, expectedBoundary, "firearm_ads_changed"u8);
            CheckBytes(cost, state, "plugin", utf8Boundary, "plugin"u8, expectedBoundary);
            CheckBytes(cost, state, "plugin", "reload", "plugin"u8, "reload"u8);
            CheckBytes(cost, state, "plugin", "x\ud800", "plugin"u8, [0x78, 0xef, 0xbf, 0xbd]);
            CheckBytes(cost, state, "", AdsOperation, [], "firearm_ads_changed"u8);
            CheckBytes(cost, state, "plugin", "", "plugin"u8, []);

            CheckOverflow(cost, state, new string('i', 129), AdsOperation);
            CheckOverflow(cost, state, new string('\u00e9', 65), AdsOperation);
            CheckOverflow(cost, state, "plugin", new string('o', 129));
            CheckOverflow(cost, state, "plugin", new string('\u00e9', 65));

            cost.Revoke();
            RequireUnavailable(cost, state, "revoked");
            Require(state.Rows.Count == 12 && state.ReplacementCalls == 0 && state.Failure is null,
                "Wrong total cost rows or a duplicate sink was invoked.");
        }
        finally
        {
            cost.Revoke();
            capture = null;
        }
        Console.WriteLine("PASS: native plugin cost encoding, byte boundaries and revoked sink");
    }

    private static void CheckBytes(NativePluginCost cost, Capture state, string id, string operation,
        ReadOnlySpan<byte> expectedId, ReadOnlySpan<byte> expectedOperation)
    {
        Sample row = ObserveOne(cost, state, id, operation);
        Require(!row.IdNull && !row.OperationNull &&
                row.IdLength == expectedId.Length && row.OperationLength == expectedOperation.Length &&
                expectedId.SequenceEqual(row.IdBytes) && expectedOperation.SequenceEqual(row.OperationBytes),
            "Wrong pointer nullness, byte lengths or exact cost payload.");
    }

    private static void CheckOverflow(NativePluginCost cost, Capture state, string id, string operation)
    {
        Sample row = ObserveOne(cost, state, id, operation);
        Require(row.IdNull && row.OperationNull && row.IdLength == 0 && row.OperationLength == 0 &&
                row.IdBytes.Length == 0 && row.OperationBytes.Length == 0,
            "An overflow must report the original null/zero rejection, not truncated data.");
    }

    private static Sample ObserveOne(NativePluginCost cost, Capture state, string id, string operation)
    {
        int before = state.Rows.Count;
        cost.Record(id, operation, Stopwatch.GetTimestamp());
        Require(state.Failure is null && state.Rows.Count == before + 1, "The sink did not record exactly one call.");
        Sample row = state.Rows[before];
        Require(row.Token == CostToken, "The bound cost token changed.");
        return row;
    }

    private static void RequireUnavailable(NativePluginCost cost, Capture state, string phase)
    {
        int before = state.Rows.Count;
        try
        {
            cost.Record("plugin", AdsOperation, Stopwatch.GetTimestamp());
        }
        catch (InvalidOperationException failure) when (failure.Message == "Native cost attribution is not bound.")
        {
            Require(state.Failure is null && state.Rows.Count == before, $"The {phase} sink was invoked.");
            return;
        }
        throw new InvalidOperationException($"Recording through a {phase} sink did not fail as expected.");
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void RecordCost(nuint token, byte* id, int idLength, byte* operation, int operationLength,
        ulong _)
    {
        Capture? state = capture;
        if (state is null) return;
        try
        {
            state.Rows.Add(new Sample(token, id == null, idLength, Copy(id, idLength),
                operation == null, operationLength, Copy(operation, operationLength)));
        }
        catch (Exception failure)
        {
            state.Failure = failure;
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void RecordUnexpectedReplacement(nuint token, byte* id, int idLength, byte* operation,
        int operationLength, ulong nanos)
    {
        if (capture is { } state) state.ReplacementCalls++;
    }

    private static byte[] Copy(byte* pointer, int length)
    {
        Require(length is >= 0 and <= 128 && (pointer != null || length == 0), "Invalid sink input span.");
        return length == 0 ? [] : new ReadOnlySpan<byte>(pointer, length).ToArray();
    }

    private static void Require(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException(message);
    }

    private sealed class Capture
    {
        internal List<Sample> Rows { get; } = new();
        internal int ReplacementCalls { get; set; }
        internal Exception? Failure { get; set; }
    }

    private sealed record Sample(nuint Token, bool IdNull, int IdLength, byte[] IdBytes,
        bool OperationNull, int OperationLength, byte[] OperationBytes);
}
