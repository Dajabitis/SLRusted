using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace SLForge.Benchmarks.Measurement;

/// <summary>
/// Shared raw-result support for real benchmark runs. This class validates the
/// invocation contract and writes an envelope only after the caller has produced
/// real samples. It never runs an operation under test itself.
/// </summary>
internal static class BenchmarkSupport
{
    private static readonly string[] KnownOptions = ["--lane", "--phase", "--case", "--config", "--out"];

    /// <summary>Reads one option value without otherwise validating the invocation.</summary>
    public static string? PeekOption(string[] args, string option)
    {
        for (int index = 0; index + 1 < args.Length; index++)
        {
            if (args[index] == option)
                return args[index + 1];
        }

        return null;
    }

    /// <summary>
    /// Loads the case, lane and sampling contract for a measurement attempt. The
    /// manifest's pair status remains NOT COMPARABLE/NOT RUN because a standalone
    /// lane run does not establish a comparable pair; this method deliberately
    /// accepts that preparation state and records it in the result separately.
    /// </summary>
    public static BenchmarkContext Load(string[] args, string expectedDomain)
    {
        Dictionary<string, string> options = ParseOptions(args);
        string lane = RequireOption(options, "--lane");
        string phase = RequireOption(options, "--phase");
        string caseId = RequireOption(options, "--case");
        string configPath = Path.GetFullPath(RequireOption(options, "--config"));
        string outPath = Path.GetFullPath(RequireOption(options, "--out"));

        if (lane is not ("legacy" or "nextgen"))
            throw new BenchmarkConfigurationException($"--lane must be 'legacy' or 'nextgen', got '{lane}'.");
        if (phase is not ("cold" or "warm"))
            throw new BenchmarkConfigurationException($"--phase must be 'cold' or 'warm', got '{phase}'.");
        if (!File.Exists(configPath))
            throw new BenchmarkConfigurationException($"Scenario configuration not found: {configPath}");

        using JsonDocument document = JsonDocument.Parse(File.ReadAllText(configPath));
        JsonElement root = document.RootElement;
        if (root.ValueKind != JsonValueKind.Object)
            throw new BenchmarkConfigurationException("Scenario configuration root must be a JSON object.");

        string suite = GetRequiredString(root, "suite");
        if (suite != "slforge-bench")
            throw new BenchmarkConfigurationException($"Expected suite 'slforge-bench', got '{suite}'.");

        string domain = GetRequiredString(root, "domain");
        if (domain != expectedDomain)
            throw new BenchmarkConfigurationException($"Expected domain '{expectedDomain}', got '{domain}'.");

        JsonElement cases = GetRequiredProperty(root, "cases");
        if (cases.ValueKind != JsonValueKind.Array)
            throw new BenchmarkConfigurationException("'cases' must be an array.");

        JsonElement? selected = null;
        foreach (JsonElement candidate in cases.EnumerateArray())
        {
            if (GetOptionalString(candidate, "caseId") == caseId)
            {
                if (selected is not null)
                    throw new BenchmarkConfigurationException($"Case '{caseId}' appears more than once.");
                selected = candidate;
            }
        }

        if (selected is null)
            throw new BenchmarkConfigurationException($"Case '{caseId}' is not present in {configPath}.");

        JsonElement selectedCase = selected.Value;
        JsonElement lanes = GetRequiredProperty(selectedCase, "lanes");
        if (!lanes.TryGetProperty(lane, out JsonElement laneInfo) || laneInfo.ValueKind != JsonValueKind.Object)
            throw new BenchmarkConfigurationException($"Case '{caseId}' does not define lane '{lane}'.");

        JsonElement sampling = GetRequiredProperty(root, "sampling");
        int warmupOps = GetRequiredInt(sampling, phase == "cold" ? "coldWarmupOps" : "warmWarmupOps");
        int measuredOps = GetRequiredInt(sampling, "measuredOps");
        int batchOps = GetRequiredInt(sampling, "batchOps");
        int repetitions = GetRequiredInt(sampling, "repetitions");
        if (measuredOps <= 0 || batchOps <= 0 || repetitions <= 0)
            throw new BenchmarkConfigurationException("measuredOps, batchOps and repetitions must be positive.");

        JsonElement inputs = GetRequiredProperty(selectedCase, "inputs");
        if (inputs.ValueKind != JsonValueKind.Object)
            throw new BenchmarkConfigurationException($"Case '{caseId}' must define an 'inputs' object.");

        JsonElement? pairComparability = null;
        if (selectedCase.TryGetProperty("comparability", out JsonElement value) && value.ValueKind == JsonValueKind.Object)
            pairComparability = value.Clone();

        return new BenchmarkContext
        {
            Suite = suite,
            Domain = domain,
            Lane = lane,
            Phase = phase,
            CaseId = caseId,
            ConfigPath = configPath,
            OutPath = outPath,
            CaseRoot = selectedCase.Clone(),
            LaneInfo = laneInfo.Clone(),
            Inputs = inputs.Clone(),
            PairComparability = pairComparability,
            InputsDigest = "sha256:" + CanonicalJsonSha256(inputs),
            WarmupOps = warmupOps,
            MeasuredOps = measuredOps,
            BatchOps = batchOps,
            Repetitions = repetitions
        };
    }

    /// <summary>
    /// Runs the caller's real operation for the fixed warmup and measured volume.
    /// One retained sample is one measured batch (not one repetition): the
    /// deterministic denominator is <c>repetitions * ceil(measuredOps / batchOps)</c>
    /// samples whose ops sum to <c>measuredOps * repetitions</c>. The allocation
    /// and timer probes are outside the per-operation hot path. No sample is
    /// dropped, and the only full blocking collection is taken once before the
    /// phase begins; no collection runs between samples or repetitions.
    /// </summary>
    public static Sample[] Measure(
        int warmupOps,
        int measuredOps,
        int batchOps,
        int repetitions,
        Action<int> runBatch)
    {
        int batchesPerRepetition = (measuredOps + batchOps - 1) / batchOps;
        var samples = new List<Sample>(repetitions * batchesPerRepetition);
        double nanosecondsPerTick = 1_000_000_000d / Stopwatch.Frequency;

        // The one allowed full blocking collection: before the phase, outside any
        // timed region. It never runs between samples or repetitions.
        GC.Collect();
        GC.WaitForPendingFinalizers();
        GC.Collect();

        for (int repetition = 0; repetition < repetitions; repetition++)
        {
            for (int done = 0; done < warmupOps;)
            {
                int ops = Math.Min(batchOps, warmupOps - done);
                runBatch(ops);
                done += ops;
            }

            for (int done = 0; done < measuredOps;)
            {
                int ops = Math.Min(batchOps, measuredOps - done);
                long beforeAllocated = GC.GetAllocatedBytesForCurrentThread();
                long before = Stopwatch.GetTimestamp();
                runBatch(ops);
                long after = Stopwatch.GetTimestamp();
                long afterAllocated = GC.GetAllocatedBytesForCurrentThread();

                long elapsedNs = (long)Math.Round((after - before) * nanosecondsPerTick);
                long allocatedBytes = Math.Max(0L, afterAllocated - beforeAllocated);
                samples.Add(new Sample(ops, Math.Max(1L, elapsedNs), allocatedBytes));
                done += ops;
            }
        }

        return samples.ToArray();
    }

    /// <summary>
    /// Writes a MEASURED envelope for a real standalone-lane run. The envelope
    /// intentionally omits the pair comparability marker (the scenario remains
    /// NOT COMPARABLE) and records that fact separately so no one can mistake the
    /// files for a legacy/NextGen comparison.
    /// </summary>
    public static int WriteMeasured(
        BenchmarkContext context,
        Sample[] samples,
        IReadOnlyDictionary<string, string> recordedTypes,
        IReadOnlyDictionary<string, object?> semanticChecks,
        string notes,
        int? effectiveBatchOps = null)
    {
        int batchOps = effectiveBatchOps ?? context.BatchOps;
        if (batchOps <= 0)
            throw new InvalidOperationException("Effective batchOps must be positive.");
        int batchesPerRepetition = (context.MeasuredOps + batchOps - 1) / batchOps;
        int expectedSamples = context.Repetitions * batchesPerRepetition;
        if (samples.Length != expectedSamples)
            throw new InvalidOperationException(
                $"Expected {expectedSamples} per-batch samples (repetitions {context.Repetitions} x {batchesPerRepetition} batches), got {samples.Length}.");
        long retainedOps = 0;
        foreach (Sample sample in samples)
            retainedOps += sample.Ops;
        long expectedOps = (long)context.MeasuredOps * context.Repetitions;
        if (retainedOps != expectedOps)
            throw new InvalidOperationException(
                $"Expected retained ops {expectedOps}, got {retainedOps}.");

        var result = new Dictionary<string, object?>
        {
            ["schemaVersion"] = 1,
            ["suite"] = context.Suite,
            ["caseId"] = context.CaseId,
            ["domain"] = context.Domain,
            ["lane"] = context.Lane,
            ["phase"] = context.Phase,
            ["status"] = "MEASURED",
            ["measurementScope"] = "standalone lane; no legacy/NextGen pair comparison",
            ["pairComparability"] = context.PairComparability is null
                ? null
                : new Dictionary<string, object?>
                {
                    ["status"] = GetOptionalString(context.PairComparability.Value, "status"),
                    ["reason"] = GetOptionalString(context.PairComparability.Value, "reason")
                },
            ["inputs"] = context.Inputs.Clone(),
            ["inputsDigest"] = context.InputsDigest,
            ["environment"] = BuildEnvironment(),
            ["targets"] = new Dictionary<string, object?>
            {
                ["requestedLane"] = context.Lane,
                ["entryPoint"] = GetOptionalString(context.LaneInfo, "target"),
                ["operation"] = GetOptionalString(context.LaneInfo, "operation"),
                ["source"] = GetOptionalString(context.LaneInfo, "source")
            },
            ["recordedProductionTypes"] = recordedTypes,
            ["warmupOps"] = context.WarmupOps,
            ["measuredOps"] = context.MeasuredOps,
            ["batchOps"] = batchOps,
            ["effectiveBatchOpsNote"] = effectiveBatchOps is null
                ? null
                : "Scheduler cycles cannot be split; the effective batch is one complete fixed-tick cycle whose units equal this batchOps.",
            ["repetitions"] = context.Repetitions,
            ["sampleGranularity"] = "per-batch",
            ["batchesPerRepetition"] = batchesPerRepetition,
            ["coldContract"] = context.Phase == "cold"
                ? "No warmup. The first retained per-batch sample is the first-call (JIT/cache) cold sample; later samples in the same process are warm-core. Cold percentiles describe the retained per-batch samples of this cold process."
                : "Warm phase: fixed warmup runs before the measured batches; all retained per-batch samples are warm.",
            ["allocationsKind"] = "thread-net",
            ["samples"] = samples,
            ["semanticChecks"] = semanticChecks,
            ["notes"] = notes
        };

        string? parent = Path.GetDirectoryName(context.OutPath);
        if (!string.IsNullOrEmpty(parent))
            Directory.CreateDirectory(parent);

        File.WriteAllText(
            context.OutPath,
            JsonSerializer.Serialize(result, new JsonSerializerOptions
            {
                WriteIndented = true,
                PropertyNamingPolicy = JsonNamingPolicy.CamelCase
            }) + Environment.NewLine,
            new UTF8Encoding(encoderShouldEmitUTF8Identifier: false));

        Console.WriteLine($"Wrote MEASURED result for {context.CaseId}/{context.Lane}/{context.Phase}: {context.OutPath}");
        Console.WriteLine("Scope: standalone lane only; pair status remains NOT COMPARABLE, so no pair metrics may be reported.");
        return 0;
    }

    private static Dictionary<string, string> ParseOptions(string[] args)
    {
        var parsed = new Dictionary<string, string>(StringComparer.Ordinal);
        for (int index = 0; index < args.Length; index++)
        {
            string key = args[index];
            if (!KnownOptions.Contains(key, StringComparer.Ordinal))
                throw new BenchmarkConfigurationException($"Unknown argument '{key}'.");
            if (parsed.ContainsKey(key))
                throw new BenchmarkConfigurationException($"Argument '{key}' was supplied more than once.");
            if (index + 1 >= args.Length || args[index + 1].StartsWith("--", StringComparison.Ordinal))
                throw new BenchmarkConfigurationException($"Argument '{key}' requires a value.");
            parsed[key] = args[++index];
        }

        return parsed;
    }

    private static string RequireOption(Dictionary<string, string> options, string key)
    {
        if (!options.TryGetValue(key, out string? value) || string.IsNullOrWhiteSpace(value))
            throw new BenchmarkConfigurationException($"Missing required argument {key}.");
        return value;
    }

    private static JsonElement GetRequiredProperty(JsonElement element, string name)
    {
        if (element.ValueKind != JsonValueKind.Object || !element.TryGetProperty(name, out JsonElement value))
            throw new BenchmarkConfigurationException($"Missing required JSON property '{name}'.");
        return value;
    }

    private static string GetRequiredString(JsonElement element, string name)
    {
        JsonElement value = GetRequiredProperty(element, name);
        if (value.ValueKind != JsonValueKind.String || string.IsNullOrEmpty(value.GetString()))
            throw new BenchmarkConfigurationException($"Property '{name}' must be a non-empty string.");
        return value.GetString()!;
    }

    private static string? GetOptionalString(JsonElement element, string name)
    {
        if (element.ValueKind != JsonValueKind.Object ||
            !element.TryGetProperty(name, out JsonElement value) ||
            value.ValueKind != JsonValueKind.String)
            return null;
        return value.GetString();
    }

    private static int GetRequiredInt(JsonElement element, string name)
    {
        JsonElement value = GetRequiredProperty(element, name);
        if (value.ValueKind != JsonValueKind.Number || !value.TryGetInt32(out int number) || number < 0)
            throw new BenchmarkConfigurationException($"Property '{name}' must be a non-negative integer.");
        return number;
    }

    private static string CanonicalJsonSha256(JsonElement value)
    {
        using var stream = new MemoryStream();
        using (var writer = new Utf8JsonWriter(stream, new JsonWriterOptions
        {
            Indented = false,
            Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping
        }))
        {
            WriteCanonical(writer, value);
        }

        return Convert.ToHexString(SHA256.HashData(stream.ToArray())).ToLowerInvariant();
    }

    private static void WriteCanonical(Utf8JsonWriter writer, JsonElement value)
    {
        switch (value.ValueKind)
        {
            case JsonValueKind.Object:
                writer.WriteStartObject();
                foreach (JsonProperty property in value.EnumerateObject().OrderBy(p => p.Name, StringComparer.Ordinal))
                {
                    writer.WritePropertyName(property.Name);
                    WriteCanonical(writer, property.Value);
                }

                writer.WriteEndObject();
                break;
            case JsonValueKind.Array:
                writer.WriteStartArray();
                foreach (JsonElement item in value.EnumerateArray())
                    WriteCanonical(writer, item);
                writer.WriteEndArray();
                break;
            default:
                value.WriteTo(writer);
                break;
        }
    }

    private static Dictionary<string, object?> BuildEnvironment()
    {
        static string? Env(string name) => Environment.GetEnvironmentVariable(name);

        return new Dictionary<string, object?>
        {
            ["os"] = RuntimeInformation.OSDescription,
            ["arch"] = RuntimeInformation.OSArchitecture.ToString(),
            ["processArch"] = RuntimeInformation.ProcessArchitecture.ToString(),
            ["runtime"] = RuntimeInformation.FrameworkDescription,
            ["processorCount"] = Environment.ProcessorCount,
            ["processId"] = Environment.ProcessId,
            ["commandLine"] = Environment.GetCommandLineArgs(),
            ["jit"] = new Dictionary<string, object?>
            {
                ["tieredCompilation"] = Env("DOTNET_TieredCompilation"),
                ["tieredPgo"] = Env("DOTNET_TieredPGO"),
                ["source"] = "benchmarks/Directory.Build.props disables TieredCompilation and TieredPGO; " +
                           "variables shown are those explicitly present at runtime"
            },
            ["gc"] = new Dictionary<string, object?>
            {
                ["serverGc"] = Env("DOTNET_gcServer"),
                ["concurrentGc"] = Env("DOTNET_gcConcurrent"),
                ["source"] = "benchmarks/Directory.Build.props sets ServerGarbageCollection=false and " +
                           "ConcurrentGarbageCollection=false; variables shown are those explicitly present at runtime"
            }
        };
    }
}

internal sealed class BenchmarkContext
{
    public string Suite { get; init; } = "";
    public string Domain { get; init; } = "";
    public string Lane { get; init; } = "";
    public string Phase { get; init; } = "";
    public string CaseId { get; init; } = "";
    public string ConfigPath { get; init; } = "";
    public string OutPath { get; init; } = "";
    public JsonElement CaseRoot { get; init; }
    public JsonElement LaneInfo { get; init; }
    public JsonElement Inputs { get; init; }
    public JsonElement? PairComparability { get; init; }
    public string InputsDigest { get; init; } = "";
    public int WarmupOps { get; init; }
    public int MeasuredOps { get; init; }
    public int BatchOps { get; init; }
    public int Repetitions { get; init; }
}

internal sealed record Sample(
    [property: JsonPropertyName("ops")] int Ops,
    [property: JsonPropertyName("elapsedNs")] long ElapsedNs,
    [property: JsonPropertyName("allocatedBytes")] long AllocatedBytes);

internal sealed class BenchmarkConfigurationException(string message) : Exception(message);
