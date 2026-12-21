using System.Text;
using System.Text.Json;
using SLForge.Host.Packages;
using static SLForge.Greenfield.Tests.Program;

namespace SLForge.Greenfield.Tests;

internal static class PackagesContracts
{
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
