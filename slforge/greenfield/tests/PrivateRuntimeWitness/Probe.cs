using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;

namespace SLForge.PrivateRuntimeWitness;

public static class Probe
{
    [UnmanagedCallersOnly]
    public static unsafe int Check(byte* root, nuint bytes)
    {
        try
        {
            if (root == null || bytes == 0 || bytes > 32_768)
                return 1;
            var expectedRoot = Normalize(new UTF8Encoding(false, true).GetString(
                new ReadOnlySpan<byte>(root, checked((int)bytes))));
            Console.WriteLine($"runtime.version={RuntimeInformation.FrameworkDescription}");
            var runtimeDirectory = Normalize(RuntimeEnvironment.GetRuntimeDirectory());
            var deps = Normalize((string?)AppContext.GetData("FX_DEPS_FILE")
                ?? throw new InvalidOperationException("FX_DEPS_FILE unavailable"));
            Console.WriteLine($"runtime.directory={runtimeDirectory}");
            Console.WriteLine($"runtime.fx_deps={deps}");
            if (!Under(expectedRoot, runtimeDirectory) || !Under(expectedRoot, deps))
                return 2;

            string[] names = OperatingSystem.IsWindows()
                ? ["hostfxr.dll", "hostpolicy.dll", "coreclr.dll"]
                : ["libhostfxr.so", "libhostpolicy.so", "libcoreclr.so"];
            using var process = Process.GetCurrentProcess();
            foreach (var name in names)
            {
                var origins = process.Modules.Cast<ProcessModule>()
                    .Where(module => string.Equals(Path.GetFileName(module.FileName), name,
                        OperatingSystem.IsWindows() ? StringComparison.OrdinalIgnoreCase : StringComparison.Ordinal))
                    .Select(module => Normalize(module.FileName))
                    .Distinct().ToArray();
                if (origins.Length != 1)
                    return 3;
                Console.WriteLine($"runtime.module.{name}={origins[0]}");
                if (!Under(expectedRoot, origins[0]))
                    return 4;
            }

            return 0;
        }
        catch (Exception exception)
        {
            Console.Error.WriteLine(exception);
            return 5;
        }
    }

    private static string Normalize(string path)
    {
        var full = Path.GetFullPath(path);
        if (OperatingSystem.IsWindows() && full.StartsWith(@"\\?\", StringComparison.Ordinal))
            return full[4..];
        return full;
    }

    private static bool Under(string root, string path)
    {
        var relative = Path.GetRelativePath(root, path);
        return relative != "." && relative != ".." && !Path.IsPathRooted(relative)
            && !relative.StartsWith($"..{Path.DirectorySeparatorChar}", StringComparison.Ordinal)
            && !relative.StartsWith($"..{Path.AltDirectorySeparatorChar}", StringComparison.Ordinal);
    }
}
