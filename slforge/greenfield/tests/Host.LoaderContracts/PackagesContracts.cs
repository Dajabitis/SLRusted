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
            File.WriteAllText(Path.Combine(package, "plugin.json"),
                "{\"id\":\"old.v1\",\"apiVersion\":1,\"entryAssembly\":\"OldV1.dll\",\"entryType\":\"OldV1\"}");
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
            Console.WriteLine("PASS: plugin manifest apiVersion 1 is refused before opening with the current-contract diagnostic");
        }
        finally
        {
            try { Directory.Delete(root, recursive: true); }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
        }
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
