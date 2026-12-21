using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using SLForge.Host.Loader;
using SLForge.Host.Packages;
using static SLForge.Greenfield.Tests.Program;

namespace SLForge.Greenfield.Tests;

internal static class PackagesContracts
{
    internal static void ApiVersionOneIsRefusedWithClearDiagnostic()
    {
        string root = Directory.CreateTempSubdirectory("slforge-manifest-v1-").FullName;
        try
        {
            string plugins = Directory.CreateDirectory(Path.Combine(root, "plugins")).FullName;
            string configs = Directory.CreateDirectory(Path.Combine(root, "configs")).FullName;
            string data = Directory.CreateDirectory(Path.Combine(root, "data")).FullName;
            string dependencies = Directory.CreateDirectory(Path.Combine(root, "dependencies")).FullName;
            string package = Directory.CreateDirectory(Path.Combine(plugins, "old-v1")).FullName;
            byte[] manifest = JsonSerializer.SerializeToUtf8Bytes(
                new { id = "old.v1", apiVersion = 1, entryAssembly = "OldV1.dll", entryType = "OldV1" });
            File.WriteAllBytes(Path.Combine(package, "plugin.json"), manifest);
            string json = "[{\"plugins\":" + JsonSerializer.Serialize(plugins) +
                ",\"configs\":" + JsonSerializer.Serialize(configs) +
                ",\"data\":" + JsonSerializer.Serialize(data) +
                ",\"dependencies\":[" + JsonSerializer.Serialize(dependencies) + "]}]";
            var host = new PluginManager<object>(static (_, _) => throw new InvalidOperationException("refused package opened"));
            var batch = ManagedPackageBatch.CaptureConfigured(Encoding.UTF8.GetBytes(json), typeof(PackagesContracts));
            var refused = batch.LoadAvailable(host);
            var refusal = refused.Single();
            bool empty;
            using (var active = host.EnterCallbacks()) empty = active.Count == 0;
            if (refusal.Id is not null and not "" ||
                !refusal.Reason.Contains("Unsupported plugin API version 1; this Host requires API version 2", StringComparison.Ordinal) ||
                !refusal.Reason.Contains("Recompile the plugin against the current SLForge SDK", StringComparison.Ordinal) ||
                !empty)
                throw new InvalidDataException($"apiVersion 1 package was not refused with the current-contract diagnostic: id={refusal.Id} empty={empty} reason={refusal.Reason}");
            // No entry DLL exists: capture must give the version diagnostic rather than trying to read it.
            ExpectInvalidData(
                () => LegacyPackages.CaptureStandalone(package, Digest(manifest), MismatchedEntryHash, typeof(PackagesContracts)),
                "Unsupported plugin API version 1; this Host requires API version 2. Recompile the plugin against the current SLForge SDK.");
            Console.WriteLine("PASS: batch discovery and pinned standalone capture refuse apiVersion 1 before opening the entry DLL");
        }
        finally
        {
            try { Directory.Delete(root, recursive: true); }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
        }
    }

    internal static void StandaloneV2LayoutHasSeparateDiagnostic()
    {
        const string entry = "Standalone.dll";
        const string layoutError = "Expected a standalone external manifest with one entry DLL.";
        string root = Directory.CreateTempSubdirectory("slforge-standalone-v2-").FullName;
        try
        {
            // A well-formed manifest must reach the entry pin check, not fail the shape/version gates.
            byte[] entryBytes = [1, 2, 3];
            File.WriteAllBytes(Path.Combine(root, entry), entryBytes);
            Require(Digest(entryBytes) != MismatchedEntryHash, "Entry pin control requires different bytes.");
            ExpectInvalidData(() => Capture(entry, [], []), $"Pinned bytes differ for '{entry}'.");

            // Every unsupported layout is still a valid v2 manifest, so report its shape, not its version.
            ExpectInvalidData(() => Capture("Standalone.txt", [], []), layoutError);
            ExpectInvalidData(() => Capture(entry, ["dependency"], []), layoutError);
            ExpectInvalidData(() => Capture(entry, [], ["Shared.dll"]), layoutError);
            Console.WriteLine("PASS: pinned standalone v2 rejects unsupported entry, dependencies and shared assemblies with the layout diagnostic");
        }
        finally
        {
            try { Directory.Delete(root, recursive: true); }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
        }

        void Capture(string entryAssembly, string[] dependencies, string[] sharedAssemblies)
        {
            byte[] manifest = JsonSerializer.SerializeToUtf8Bytes(new
            {
                id = "standalone.v2", apiVersion = 2, entryAssembly, entryType = "Standalone", dependencies, sharedAssemblies
            });
            File.WriteAllBytes(Path.Combine(root, "plugin.json"), manifest);
            LegacyPackages.CaptureStandalone(root, Digest(manifest), MismatchedEntryHash, typeof(PackagesContracts));
        }
    }

    private static readonly string MismatchedEntryHash = new('0', 64);

    private static string Digest(byte[] bytes) => Convert.ToHexString(SHA256.HashData(bytes));

    private static void ExpectInvalidData(Action action, string message)
    {
        try { action(); }
        catch (InvalidDataException failure)
        {
            Require(StringComparer.Ordinal.Equals(failure.Message, message),
                $"Expected '{message}' but received '{failure.Message}'.");
            return;
        }
        throw new InvalidDataException($"Expected refusal: {message}");
    }

    internal static void InstallationScopeMissingFieldsAreRejected()
    {
        string root = Directory.CreateTempSubdirectory("slforge-installation-scope-").FullName;
        try
        {
            string plugins = Directory.CreateDirectory(Path.Combine(root, "plugins")).FullName;
            string configs = Directory.CreateDirectory(Path.Combine(root, "configs")).FullName;
            string data = Directory.CreateDirectory(Path.Combine(root, "data")).FullName;
            var fields = new Dictionary<string, string>
            {
                ["plugins"] = JsonSerializer.Serialize(plugins),
                ["configs"] = JsonSerializer.Serialize(configs),
                ["data"] = JsonSerializer.Serialize(data),
                ["dependencies"] = "[]",
            };

            Accept(Json(fields));
            foreach (string missing in new[] { "plugins", "configs", "data", "dependencies" })
            {
                var omitted = new Dictionary<string, string>(fields);
                omitted.Remove(missing);
                Reject(Json(omitted), $"missing required field '{missing}'");
            }
            var nonString = new Dictionary<string, string>(fields) { ["plugins"] = "1" };
            Reject(Json(nonString), "must be strings");
            Console.WriteLine("PASS: installation scope missing required fields and non-string paths throw clear InvalidDataException");
        }
        finally
        {
            try { Directory.Delete(root, recursive: true); }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
        }

        static string Json(Dictionary<string, string> values) =>
            "[{" + string.Join(",", values.Select(pair =>
                JsonSerializer.Serialize(pair.Key) + ":" + pair.Value)) + "}]";

        static void Accept(string json)
        {
            var batch = ManagedPackageBatch.CaptureConfigured(Encoding.UTF8.GetBytes(json), typeof(PackagesContracts));
            Require(batch is not null, "Valid scope inventory did not produce a batch.");
        }

        static void Reject(string json, string reason)
        {
            try
            {
                ManagedPackageBatch.CaptureConfigured(Encoding.UTF8.GetBytes(json), typeof(PackagesContracts));
                throw new InvalidDataException($"Malformed installation scope was accepted: {reason}.");
            }
            catch (InvalidDataException failure) when (failure.Message.Contains(reason, StringComparison.Ordinal)) { }
        }
    }
}
