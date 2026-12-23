using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;

namespace SLForge.Benchmarks.Lifecycle;

/// <summary>
/// CLI front end for the lifecycle benchmark cells. The reviewed case set is
/// NOT COMPARABLE: the NextGen runtime has no managed plugin load/reload path.
/// Every cell therefore emits a complete NOT RUN envelope with empty samples,
/// fixed inputs and explicit evidence instead of manufacturing a measurement.
/// </summary>
internal static class Program
{
    private static readonly string[] KnownOptions = ["--lane", "--phase", "--case", "--config", "--out"];

    public static int Main(string[] args)
    {
        try
        {
            var options = ParseOptions(args);
            string lane = RequireOption(options, "--lane");
            string phase = RequireOption(options, "--phase");
            string caseId = RequireOption(options, "--case");
            string configPath = Path.GetFullPath(RequireOption(options, "--config"));
            string outPath = Path.GetFullPath(RequireOption(options, "--out"));

            if (lane is not ("legacy" or "nextgen"))
                throw new ConfigurationException($"--lane must be 'legacy' or 'nextgen', got '{lane}'.");
            if (phase is not ("cold" or "warm"))
                throw new ConfigurationException($"--phase must be 'cold' or 'warm', got '{phase}'.");
            if (!File.Exists(configPath))
                throw new ConfigurationException($"Scenario configuration not found: {configPath}");

            using JsonDocument document = JsonDocument.Parse(File.ReadAllText(configPath));
            JsonElement root = document.RootElement;
            if (root.ValueKind != JsonValueKind.Object)
                throw new ConfigurationException("Scenario configuration root must be a JSON object.");

            string suite = GetRequiredString(root, "suite");
            string domain = GetRequiredString(root, "domain");
            if (domain != "lifecycle")
                throw new ConfigurationException($"Expected domain 'lifecycle', got '{domain}'.");

            JsonElement cases = GetRequiredProperty(root, "cases");
            if (cases.ValueKind != JsonValueKind.Array)
                throw new ConfigurationException("'cases' must be an array.");

            JsonElement? selected = null;
            foreach (JsonElement candidate in cases.EnumerateArray())
            {
                if (GetOptionalString(candidate, "caseId") == caseId)
                {
                    if (selected is not null)
                        throw new ConfigurationException($"Case '{caseId}' appears more than once.");
                    selected = candidate;
                }
            }

            if (selected is null)
                throw new ConfigurationException($"Case '{caseId}' is not present in {configPath}.");

            JsonElement selectedCase = selected.Value;
            string caseStatus = GetRequiredString(selectedCase, "status");
            if (caseStatus != "NOT RUN")
                throw new ConfigurationException(
                    $"Case '{caseId}' has status '{caseStatus}'. This harness only prepares NOT RUN cells.");

            JsonElement comparability = GetRequiredProperty(selectedCase, "comparability");
            string comparabilityStatus = GetRequiredString(comparability, "status");
            string comparabilityReason = GetRequiredString(comparability, "reason");
            if (comparabilityStatus != "NOT COMPARABLE")
                throw new ConfigurationException(
                    $"Case '{caseId}' is not marked NOT COMPARABLE. This harness implements only the reviewed " +
                    "NOT COMPARABLE evidence path; no surrogate or unpaired execution is permitted.");

            JsonElement lanes = GetRequiredProperty(selectedCase, "lanes");
            if (!lanes.TryGetProperty(lane, out JsonElement laneInfo) || laneInfo.ValueKind != JsonValueKind.Object)
                throw new ConfigurationException($"Case '{caseId}' does not define lane '{lane}'.");

            JsonElement sampling = GetRequiredProperty(root, "sampling");
            int warmupOps = GetRequiredInt(sampling, phase == "cold" ? "coldWarmupOps" : "warmWarmupOps");
            int measuredOps = GetRequiredInt(sampling, "measuredOps");
            int batchOps = GetRequiredInt(sampling, "batchOps");
            int repetitions = GetRequiredInt(sampling, "repetitions");

            JsonElement inputs = GetRequiredProperty(selectedCase, "inputs");
            string inputsDigest = CanonicalInputsDigest(inputs);

            var result = new Dictionary<string, object?>
            {
                ["schemaVersion"] = 1,
                ["suite"] = suite,
                ["caseId"] = caseId,
                ["domain"] = domain,
                ["lane"] = lane,
                ["phase"] = phase,
                ["status"] = "NOT RUN",
                ["notRunReason"] =
                    "The legacy/NextGen lifecycle pair is NOT COMPARABLE; no measurement was taken. " +
                    comparabilityReason,
                ["comparability"] = new Dictionary<string, object?>
                {
                    ["status"] = comparabilityStatus,
                    ["reason"] = comparabilityReason
                },
                ["inputs"] = inputs.Clone(),
                ["inputsDigest"] = inputsDigest,
                ["environment"] = BuildEnvironment(),
                ["targets"] = new Dictionary<string, object?>
                {
                    ["requestedLane"] = lane,
                    ["entryPoint"] = GetOptionalString(laneInfo, "target"),
                    ["operation"] = GetOptionalString(laneInfo, "operation"),
                    ["source"] = GetOptionalString(laneInfo, "source")
                },
                ["recordedProductionTypes"] = new Dictionary<string, object?>
                {
                    ["legacyLoad"] = LifecycleTargets.LegacyLoad,
                    ["legacyReload"] = LifecycleTargets.LegacyReload,
                    ["legacyUnload"] = LifecycleTargets.LegacyUnload,
                    ["nextGenEnable"] = LifecycleTargets.NextGenEnable,
                    ["nextGenUnload"] = LifecycleTargets.NextGenUnload,
                    ["nextGenLease"] = LifecycleTargets.NextGenLease
                },
                ["warmupOps"] = warmupOps,
                ["measuredOps"] = measuredOps,
                ["batchOps"] = batchOps,
                ["repetitions"] = repetitions,
                ["samples"] = Array.Empty<object>(),
                ["notes"] =
                    "No samples exist because no operation was executed. The lifecycle APIs named above are " +
                    "recorded as production entry points, not invoked. A comparison requires a real, reviewed " +
                    "NextGen managed plugin load/reload boundary."
            };

            string? parent = Path.GetDirectoryName(outPath);
            if (!string.IsNullOrEmpty(parent))
                Directory.CreateDirectory(parent);

            File.WriteAllText(
                outPath,
                JsonSerializer.Serialize(result, new JsonSerializerOptions
                {
                    WriteIndented = true,
                    PropertyNamingPolicy = JsonNamingPolicy.CamelCase
                }) + Environment.NewLine,
                new UTF8Encoding(encoderShouldEmitUTF8Identifier: false));

            Console.WriteLine($"Wrote NOT RUN result for {caseId}/{lane}/{phase}: {outPath}");
            Console.WriteLine("Pair status: NOT COMPARABLE (no measurements taken).");
            return 0;
        }
        catch (ConfigurationException error)
        {
            Console.Error.WriteLine($"Configuration error: {error.Message}");
            return 2;
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"Lifecycle benchmark harness failed: {error.Message}");
            return 1;
        }
    }

    private static Dictionary<string, string> ParseOptions(string[] args)
    {
        var parsed = new Dictionary<string, string>(StringComparer.Ordinal);
        for (int index = 0; index < args.Length; index++)
        {
            string key = args[index];
            if (!KnownOptions.Contains(key, StringComparer.Ordinal))
                throw new ConfigurationException($"Unknown argument '{key}'.");
            if (parsed.ContainsKey(key))
                throw new ConfigurationException($"Argument '{key}' was supplied more than once.");
            if (index + 1 >= args.Length || args[index + 1].StartsWith("--", StringComparison.Ordinal))
                throw new ConfigurationException($"Argument '{key}' requires a value.");
            parsed[key] = args[++index];
        }

        return parsed;
    }

    private static string RequireOption(Dictionary<string, string> options, string key)
    {
        if (!options.TryGetValue(key, out string? value) || string.IsNullOrWhiteSpace(value))
            throw new ConfigurationException($"Missing required argument {key}.");
        return value;
    }

    private static JsonElement GetRequiredProperty(JsonElement element, string name)
    {
        if (element.ValueKind != JsonValueKind.Object || !element.TryGetProperty(name, out JsonElement value))
            throw new ConfigurationException($"Missing required JSON property '{name}'.");
        return value;
    }

    private static string GetRequiredString(JsonElement element, string name)
    {
        JsonElement value = GetRequiredProperty(element, name);
        if (value.ValueKind != JsonValueKind.String || string.IsNullOrEmpty(value.GetString()))
            throw new ConfigurationException($"Property '{name}' must be a non-empty string.");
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
            throw new ConfigurationException($"Property '{name}' must be a non-negative integer.");
        return number;
    }

    // Canonical inputs digest shared with benchmarks/reporting/bench_report.py and
    // benchmarks/shared/NotRunHarness.cs: SHA-256 over UTF-8 canonical JSON with
    // object keys sorted ascending ordinal and no insignificant whitespace.
    private static string CanonicalInputsDigest(JsonElement inputs)
    {
        using var buffer = new MemoryStream();
        using (var writer = new Utf8JsonWriter(buffer, new JsonWriterOptions
        {
            Indented = false,
            Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping
        }))
        {
            WriteCanonical(writer, inputs);
        }

        byte[] digest = SHA256.HashData(buffer.ToArray());
        return "sha256:" + Convert.ToHexString(digest).ToLowerInvariant();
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
            case JsonValueKind.String:
                writer.WriteStringValue(value.GetString());
                break;
            case JsonValueKind.Number:
                if (value.TryGetInt64(out long integer))
                    writer.WriteNumberValue(integer);
                else if (value.TryGetDecimal(out decimal fractional))
                    writer.WriteNumberValue(fractional);
                else
                    writer.WriteNumberValue(value.GetDouble());
                break;
            case JsonValueKind.True:
                writer.WriteBooleanValue(true);
                break;
            case JsonValueKind.False:
                writer.WriteBooleanValue(false);
                break;
            case JsonValueKind.Null:
                writer.WriteNullValue();
                break;
            default:
                throw new ConfigurationException($"Unsupported JSON value kind '{value.ValueKind}' in benchmark inputs.");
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

    private sealed class ConfigurationException(string message) : Exception(message);
}
