using System.Text.Json;
using SLForge.Benchmarks.Measurement;
using SLForge.Benchmarks.NotRun;
using SLForge.SDK.Plugin;

namespace SLForge.Benchmarks.Interop;

/// <summary>
/// Real standalone legacy ABI measurement for the scalar/string and framed
/// envelope round-trip cases. Both use the public SLForge.SDK.Plugin AbiWriter
/// and AbiReader only. No NextGen ABI/wire counter exists in the repository, so
/// NextGen requests, and the native ingress/service cases, remain NOT RUN.
/// </summary>
internal static class InteropMeasurement
{
    public static int Run(string[] args, IReadOnlyDictionary<string, string> recordedTypes)
    {
        if (BenchmarkSupport.PeekOption(args, "--lane") != "legacy")
            return NotRunHarness.Run(args, "interop", recordedTypes);

        // Only these two cases have a supported standalone public boundary. The
        // other legacy interop cases require the host ingress/native service
        // surface and are intentionally handled by the NOT RUN guard below.
        string? configPath = BenchmarkSupport.PeekOption(args, "--config");
        string? caseId = BenchmarkSupport.PeekOption(args, "--case");
        if (string.IsNullOrWhiteSpace(configPath) || string.IsNullOrWhiteSpace(caseId) || !File.Exists(configPath))
            return NotRunHarness.Run(args, "interop", recordedTypes);

        string category;
        try
        {
            using JsonDocument document = JsonDocument.Parse(File.ReadAllText(configPath));
            JsonElement root = document.RootElement;
            category = root.GetProperty("cases").EnumerateArray()
                .FirstOrDefault(item => item.TryGetProperty("caseId", out JsonElement id) && id.GetString() == caseId)
                .GetProperty("category").GetString() ?? "";
        }
        catch
        {
            return NotRunHarness.Run(args, "interop", recordedTypes);
        }

        if (category is not ("marshalling" or "serialization"))
            return NotRunHarness.Run(args, "interop", recordedTypes);

        try
        {
            BenchmarkContext context = BenchmarkSupport.Load(args, "interop");
            (Action<int> runBatch, Func<Dictionary<string, object?>> buildChecks) = category == "marshalling"
                ? BuildMarshalling(context)
                : BuildSerialization(context);
            Sample[] samples = BenchmarkSupport.Measure(
                context.WarmupOps,
                context.MeasuredOps,
                context.BatchOps,
                context.Repetitions,
                runBatch);
            Dictionary<string, object?> checks = buildChecks();

            return BenchmarkSupport.WriteMeasured(
                context,
                samples,
                recordedTypes,
                checks,
                "Real legacy ABI round-trip through the public AbiWriter/AbiReader. " +
                "This is a standalone legacy-lane measurement for a case with no NextGen ABI counterpart " +
                "in the repository. The pair remains NOT COMPARABLE; no pair comparison or performance " +
                "claim is valid from this file alone.");
        }
        catch (BenchmarkConfigurationException error)
        {
            Console.Error.WriteLine($"Configuration error: {error.Message}");
            return 2;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"Benchmark harness failed: {error.Message}");
            return 1;
        }
    }

    private static (Action<int> RunBatch, Func<Dictionary<string, object?>> BuildChecks) BuildMarshalling(BenchmarkContext context)
    {
        JsonElement inputs = context.Inputs;
        int payloadBytes = GetInputInt(inputs, "payloadBytes");
        int fieldCount = GetInputInt(inputs, "fieldCount");
        int stringCount = GetInputInt(inputs, "stringCount");
        int seed = GetInputInt(inputs, "seed");
        if (fieldCount < 1 || stringCount < 1)
            throw new InvalidOperationException("fieldCount and stringCount must be positive.");
        string[] strings = BuildStrings(seed, stringCount, payloadBytes);
        long roundTrips = 0;

        void RunBatch(int ops)
        {
            for (int index = 0; index < ops; index++)
            {
                var writer = new AbiWriter();
                writer.UInt32(0x41424931u);
                writer.Int32(seed);
                writer.Int32(fieldCount);
                writer.Int32(stringCount);
                for (int field = 0; field < fieldCount; field++)
                    WriteField(writer, field, seed);
                for (int text = 0; text < stringCount; text++)
                    writer.String(strings[text]);

                byte[] bytes = writer.ToArray();
                var reader = new AbiReader(bytes);
                if (reader.UInt32() != 0x41424931u || reader.Int32() != seed ||
                    reader.Int32() != fieldCount || reader.Int32() != stringCount)
                    throw new InvalidOperationException("ABI scalar header round-trip mismatch.");
                for (int field = 0; field < fieldCount; field++)
                    VerifyField(ref reader, field, seed);
                for (int text = 0; text < stringCount; text++)
                {
                    if (!string.Equals(reader.String(), strings[text], StringComparison.Ordinal))
                        throw new InvalidOperationException("ABI string round-trip mismatch.");
                }

                reader.Finish();
                roundTrips++;
            }
        }

        Dictionary<string, object?> BuildChecks()
        {
            long expected = (long)(context.WarmupOps + context.MeasuredOps) * context.Repetitions;
            if (roundTrips != expected)
                throw new InvalidOperationException(
                    $"{context.CaseId}: {roundTrips} round-trip(s); expected {expected}.");
            return new Dictionary<string, object?>
            {
                ["roundTrips"] = roundTrips,
                ["expectedRoundTrips"] = expected,
                ["payloadBytes"] = payloadBytes,
                ["fieldCount"] = fieldCount,
                ["stringCount"] = stringCount,
                ["seed"] = seed,
                ["codec"] = "SLForge.SDK.Plugin.AbiWriter + AbiReader"
            };
        }

        return (RunBatch, BuildChecks);
    }

    private static (Action<int> RunBatch, Func<Dictionary<string, object?>> BuildChecks) BuildSerialization(BenchmarkContext context)
    {
        JsonElement inputs = context.Inputs;
        int payloadBytes = GetInputInt(inputs, "payloadBytes");
        int fieldCount = GetInputInt(inputs, "fieldCount");
        int seed = GetInputInt(inputs, "seed");
        if (fieldCount < 1)
            throw new InvalidOperationException("fieldCount must be positive.");
        string payload = BuildString(seed, 0, payloadBytes);
        long roundTrips = 0;

        void RunBatch(int ops)
        {
            for (int index = 0; index < ops; index++)
            {
                var writer = new AbiWriter();
                writer.UInt32(0x454E5631u);
                writer.UInt32(1u);
                writer.Int32(seed);
                writer.Int32(fieldCount);
                writer.Int32(payloadBytes);
                for (int field = 0; field < fieldCount; field++)
                    WriteField(writer, field, seed);
                writer.String(payload);

                byte[] frame = writer.ToArray();
                var reader = new AbiReader(frame);
                if (reader.UInt32() != 0x454E5631u || reader.UInt32() != 1u ||
                    reader.Int32() != seed || reader.Int32() != fieldCount || reader.Int32() != payloadBytes)
                    throw new InvalidOperationException("ABI envelope header round-trip mismatch.");
                for (int field = 0; field < fieldCount; field++)
                    VerifyField(ref reader, field, seed);
                if (!string.Equals(reader.String(), payload, StringComparison.Ordinal))
                    throw new InvalidOperationException("ABI envelope payload round-trip mismatch.");
                reader.Finish();
                roundTrips++;
            }
        }

        Dictionary<string, object?> BuildChecks()
        {
            long expected = (long)(context.WarmupOps + context.MeasuredOps) * context.Repetitions;
            if (roundTrips != expected)
                throw new InvalidOperationException(
                    $"{context.CaseId}: {roundTrips} round-trip(s); expected {expected}.");
            return new Dictionary<string, object?>
            {
                ["roundTrips"] = roundTrips,
                ["expectedRoundTrips"] = expected,
                ["payloadBytes"] = payloadBytes,
                ["fieldCount"] = fieldCount,
                ["seed"] = seed,
                ["frameMagic"] = "0x454E5631",
                ["codec"] = "SLForge.SDK.Plugin.AbiWriter + AbiReader (framed envelope)"
            };
        }

        return (RunBatch, BuildChecks);
    }

    private static void WriteField(AbiWriter writer, int field, int seed)
    {
        switch (field % 4)
        {
            case 0:
                writer.Int32(seed + field);
                break;
            case 1:
                writer.Int64(seed + (long)field);
                break;
            case 2:
                writer.Double(seed + field + 0.5d);
                break;
            default:
                writer.Bool((seed + field) % 2 == 0);
                break;
        }
    }

    private static void VerifyField(ref AbiReader reader, int field, int seed)
    {
        switch (field % 4)
        {
            case 0:
                if (reader.Int32() != seed + field)
                    throw new InvalidOperationException("ABI Int32 field mismatch.");
                break;
            case 1:
                if (reader.Int64() != seed + (long)field)
                    throw new InvalidOperationException("ABI Int64 field mismatch.");
                break;
            case 2:
                if (reader.Double() != seed + field + 0.5d)
                    throw new InvalidOperationException("ABI Double field mismatch.");
                break;
            default:
                if (reader.Bool() != ((seed + field) % 2 == 0))
                    throw new InvalidOperationException("ABI Bool field mismatch.");
                break;
        }
    }

    private static string[] BuildStrings(int seed, int count, int totalBytes)
    {
        int each = Math.Max(1, totalBytes / count);
        var strings = new string[count];
        for (int index = 0; index < count; index++)
            strings[index] = BuildString(seed, index, each);
        return strings;
    }

    private static string BuildString(int seed, int index, int length)
    {
        string prefix = $"bench-{seed}-{index}:";
        if (prefix.Length >= length)
            return prefix[..length];
        return prefix + new string('s', length - prefix.Length);
    }

    private static int GetInputInt(JsonElement inputs, string name)
    {
        if (inputs.ValueKind != JsonValueKind.Object || !inputs.TryGetProperty(name, out JsonElement value) ||
            value.ValueKind != JsonValueKind.Number || !value.TryGetInt32(out int number))
            throw new InvalidOperationException($"Missing or invalid integer input '{name}'.");
        return number;
    }
}
