using System.Reflection;
using System.Text;
using System.Text.Json;
using SLForge.InProcess;

namespace SLForge.NamedAdmission.Tests;

internal static unsafe class Program
{
    private static void Main(string[] args)
    {
        if (args is ["--cost-duration"])
        {
            VerifyCostDurations();
            return;
        }

        string work = Path.Combine(AppContext.BaseDirectory, $"named-admission-{Guid.NewGuid():N}");
        string marker = Path.Combine(work, "lifecycle.txt");
        string? previous = Environment.GetEnvironmentVariable(AdmissionProbe.MarkerVariable);
        Environment.SetEnvironmentVariable(AdmissionProbe.MarkerVariable, marker);
        delegate* unmanaged[Cdecl]<int> start = &EntryPoint.StartHost;
        delegate* unmanaged[Cdecl]<int> stop = &EntryPoint.StopHost;
        bool started = false;
        int stopStatus = -1;
        try
        {
            started = start() == 0;
            Check(started, "Named Host startup failed");
            string legacy = Path.Combine(AppContext.BaseDirectory, "LegacyAdmissionProbe.dll");
            string current = typeof(AdmissionProbe).Assembly.Location;
            string entryType = typeof(AdmissionProbe).FullName!;

            void Rejected(string package, string expected, string? also = null, bool recompile = false)
            {
                TextWriter previousError = Console.Error;
                using var diagnostic = new StringWriter();
                int status;
                try
                {
                    Console.SetError(diagnostic);
                    status = Load(package);
                }
                finally
                {
                    Console.SetError(previousError);
                }
                string message = diagnostic.ToString();
                Check(status == 2, $"Expected a refusal for {Path.GetFileName(package)}; returned {status}: {message}");
                Check(message.Contains(expected, StringComparison.Ordinal), message);
                if (also is not null)
                    Check(message.Contains(also, StringComparison.Ordinal), message);
                if (recompile)
                    Check(message.Contains("Recompile the plugin against the current SLForge SDK.",
                        StringComparison.Ordinal), message);
                Check(ReadPluginList() == "no plugins loaded", "rejected plugin registered no ID");
                Check(!File.Exists(marker), "rejected plugin did not start its constructor or OnEnabled");
            }

            Rejected(Stage(work, "old-manifest", legacy, entryType, 1),
                "Unsupported plugin API version 1", recompile: true);
            Rejected(Stage(work, "old-sdk", legacy, entryType, 2),
                "Incompatible SLForge SDK reference: SLForge.SDK, Version=1.0.0.0",
                "This Host requires SLForge.SDK, Version=2.0.0.0", recompile: true);

            string duplicate = Directory.CreateDirectory(Path.Combine(work, "duplicate-field")).FullName;
            File.WriteAllText(Path.Combine(duplicate, "plugin.json"),
                """{"id":"duplicate-field","apiVersion":2,"entryAssembly":"Missing.dll","entryType":"Ordinary","ENTRYTYPE":"Ordinary"}""");
            Rejected(duplicate, "Duplicate sidecar manifest field.");

            Check(Load(Stage(work, "current-sdk", current, entryType, 2)) == 0, "current SDK load failed");
            Check(ReadPluginList() == "current-sdk api=2 seq=1", "current SDK registration succeeded");
            Check(File.ReadAllLines(marker).SequenceEqual(["constructed", "enabled"]),
                "current plugin reached constructor and OnEnabled once each");
        }
        finally
        {
            if (started)
                stopStatus = stop();
            Environment.SetEnvironmentVariable(AdmissionProbe.MarkerVariable, previous);
            if (Directory.Exists(work))
                Directory.Delete(work, recursive: true);
        }
        Check(stopStatus == 0, $"Named Host shutdown returned {stopStatus}");
        Console.WriteLine("PASS: Named rejected old manifest and old SDK reference before activation; current activated.");
    }

    private static int Load(string directory)
    {
        byte[] path = Encoding.UTF8.GetBytes(directory);
        delegate* unmanaged[Cdecl]<int, byte*, int, int> command = &EntryPoint.HostCommand;
        fixed (byte* bytes = path)
            return command(1, bytes, path.Length);
    }

    private static string ReadPluginList()
    {
        byte placeholder = (byte)' ';
        byte* output = stackalloc byte[256];
        int written = 0;
        delegate* unmanaged[Cdecl]<int, byte*, int, byte*, int, int*, int> getText = &EntryPoint.HostCommandText;
        int status = getText(4, &placeholder, 1, output, 256, &written);
        Check(status == 0 && written is > 0 and <= 256, $"Named Host list returned {status}/{written}");
        return Encoding.UTF8.GetString(new ReadOnlySpan<byte>(output, written));
    }

    private static string Stage(string root, string id, string image, string entryType, int apiVersion)
    {
        string directory = Path.Combine(root, id);
        Directory.CreateDirectory(directory);
        string entryAssembly = Path.GetFileName(image);
        File.Copy(image, Path.Combine(directory, entryAssembly));
        File.WriteAllText(Path.Combine(directory, "plugin.json"),
            JsonSerializer.Serialize(new { ID = id, EntryAssembly = entryAssembly, EntryType = entryType, ApiVERSION = apiVersion }));
        return directory;
    }

    private static void VerifyCostDurations()
    {
        // Supply fixed clock samples without sleeping or making the Host's clock part of its public API.
        Type manager = typeof(EntryPoint).Assembly.GetType("SLForge.InProcess.PluginManager", throwOnError: true)!;
        var convert = manager.GetMethod("ElapsedNanoseconds", BindingFlags.Static | BindingFlags.NonPublic)!
            .CreateDelegate<Func<long, long, ulong>>();
        (long Ticks, long Frequency, ulong Expected)[] cases =
        [
            (-1, 1_000_000_000, 0), (0, 1_000_000_000, 0),
            (1, 3, 333_333_333), (2, 3, 666_666_666), (3, 3, 1_000_000_000),
            (125, 10_000_000, 12_500),
            (9_223_372_036, 1_000_000_000, 9_223_372_036UL),
            (9_223_372_037, 1_000_000_000, 9_223_372_037UL),
            (10_000_000_000, 1_000_000_000, 10_000_000_000UL),
            (9_223_372_037, 10_000_000, 922_337_203_700UL),
            (long.MaxValue, 1_000_000_000, (ulong)long.MaxValue),
            (long.MaxValue, 500_000_000, ulong.MaxValue - 1),
            (long.MaxValue, 499_999_999, ulong.MaxValue),
            (long.MaxValue, 1, ulong.MaxValue),
            (long.MaxValue, long.MaxValue, 1_000_000_000)
        ];
        foreach (var (ticks, frequency, expected) in cases)
        {
            ulong actual = convert(ticks, frequency);
            Check(actual == expected, $"Cost clock: {ticks} ticks at {frequency} Hz: {actual} ns instead of {expected} ns.");
        }
        Console.WriteLine($"PASS: {cases.Length} Named cost-duration conversions");
    }

    private static void Check(bool condition, string message)
    {
        if (!condition)
            throw new InvalidOperationException(message);
    }
}
