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
                () => SidecarPackages.CaptureStandalone(package, Digest(manifest), MismatchedEntryHash, typeof(PackagesContracts)),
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
            SidecarPackages.CaptureStandalone(root, Digest(manifest), MismatchedEntryHash, typeof(PackagesContracts));
        }
    }

    internal static void SidecarManifestRejectsDuplicateFields()
    {
        const string entry = "Ordinary.dll";
        const string duplicateError = "Duplicate sidecar manifest field.";
        const string manifestFields =
            """{"iD":"ordinary.v2","APIVERSION":2,"EntryAssembly":"Ordinary.dll","ENTRyTYpe":"Ordinary" """;
        string root = Directory.CreateTempSubdirectory("slforge-sidecar-fields-").FullName;
        try
        {
            string plugins = Directory.CreateDirectory(Path.Combine(root, "plugins")).FullName;
            string configs = Directory.CreateDirectory(Path.Combine(root, "configs")).FullName;
            string data = Directory.CreateDirectory(Path.Combine(root, "data")).FullName;
            string package = Directory.CreateDirectory(Path.Combine(plugins, "ordinary")).FullName;
            string manifestPath = Path.Combine(package, "plugin.json");
            byte[] scopes = JsonSerializer.SerializeToUtf8Bytes(
                new[] { new { plugins, configs, data, dependencies = Array.Empty<string>() } });
            var host = new PluginManager<object>(static (_, _) => throw new InvalidOperationException("ambiguous package opened"));

            foreach (string fieldName in new[] { "ENTRyTYpe", "entryType" })
            {
                byte[] malformed = Encoding.UTF8.GetBytes(manifestFields + $",\"{fieldName}\":\"Ordinary\"}}");
                File.WriteAllBytes(manifestPath, malformed);
                ExpectInvalidData(() => Capture(malformed), duplicateError);

                var batch = ManagedPackageBatch.CaptureConfigured(scopes, typeof(PackagesContracts));
                var refusal = batch.LoadAvailable(host).Single();
                Require(refusal.Id is null && refusal.Origin == package && refusal.Reason == duplicateError,
                    "Ambiguous sidecar was not refused at manifest discovery.");
                using var active = host.EnterCallbacks();
                Require(active.Count == 0, "Ambiguous sidecar changed the plugin roster.");
            }

            // Unique mixed-case fields still reach the entry pin check in a valid v2 sidecar.
            byte[] entryBytes = [1, 2, 3];
            Require(Digest(entryBytes) != MismatchedEntryHash, "Entry pin control requires different bytes.");
            File.WriteAllBytes(Path.Combine(package, entry), entryBytes);
            byte[] valid = Encoding.UTF8.GetBytes(manifestFields + "}");
            File.WriteAllBytes(manifestPath, valid);
            ExpectInvalidData(() => Capture(valid), $"Pinned bytes differ for '{entry}'.");
            Console.WriteLine("PASS: known duplicate sidecar fields are refused before entry access; unique mixed-case v2 fields still parse");

            void Capture(byte[] manifest) =>
                SidecarPackages.CaptureStandalone(package, Digest(manifest), MismatchedEntryHash, typeof(PackagesContracts));
        }
        finally
        {
            try { Directory.Delete(root, recursive: true); }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
        }
    }

    internal static void ArchivesAreReadLikeDirectories()
    {
        string root = Directory.CreateTempSubdirectory("slforge-zip-").FullName;
        try
        {
            foreach (string folder in new[] { "", "Sample/" })
            {
                var files = Pack((folder + "plugin.json", "{}"), (folder + "Sample.dll", "image"), ("__MACOSX/._x", "x"));
                Require(files.Names().Order().SequenceEqual(["Sample.dll", "plugin.json"]), "Unexpected archive files.");
                Require(Encoding.UTF8.GetString(files.Read("Sample.dll", 5)) == "image", "Unexpected archive bytes.");
                ExpectInvalidData(() => files.Read("Sample.dll", 4), "'Sample.dll' in the plugin archive is too large.");
                ExpectInvalidData(() => files.Read("../plugin.json", 9), "The plugin archive has no '../plugin.json'.");
            }
            ExpectInvalidData(() => Pack(("plugin.json", "{}"), ("../up.dll", "x")),
                "A plugin archive cannot have subfolders: '../up.dll'.");
            ExpectInvalidData(() => Pack(("a.dll", "x"), ("a.dll", "y")), "The plugin archive has 'a.dll' twice.");
            Console.WriteLine("PASS: plugin archives are read in memory, with their sizes, names and subfolders checked");
        }
        finally { Directory.Delete(root, recursive: true); }

        ZipFiles Pack(params (string Name, string Text)[] files)
        {
            string path = Path.Combine(root, "Sample.zip");
            File.Delete(path);
            using (var archive = System.IO.Compression.ZipFile.Open(path, System.IO.Compression.ZipArchiveMode.Create))
                foreach (var (name, text) in files)
                {
                    using var stream = archive.CreateEntry(name).Open();
                    stream.Write(Encoding.UTF8.GetBytes(text));
                }
            return new ZipFiles(path);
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
