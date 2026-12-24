using System.Globalization;
using System.Reflection;
using SLForge.NextGen.Tests;

// Zero-dependency test runner entry point.
//
//   dotnet run --project slforge/nextgen/SLForge.NextGen.Tests
//   dotnet run --project slforge/nextgen/SLForge.NextGen.Tests -- --filter Damage
//   dotnet run --project slforge/nextgen/SLForge.NextGen.Tests -- --list
//
// Exit code: 0 only when at least one test was discovered, every discovered test
// was executed and recorded (no skipped/missing tests), and every test passed.

CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
CultureInfo.CurrentUICulture = CultureInfo.InvariantCulture;

var filter = default(string);
var listOnly = false;

for (var i = 0; i < args.Length; i++)
{
    switch (args[i])
    {
        case "--filter":
            if (i + 1 >= args.Length)
            {
                Console.Error.WriteLine("--filter requires a value.");
                return 2;
            }

            filter = args[++i];
            break;
        case "--list":
            listOnly = true;
            break;
        case "--help":
        case "-h":
            Console.WriteLine("Usage: SLForge.NextGen.Tests [--filter <substring>] [--list]");
            return 0;
        default:
            Console.Error.WriteLine($"Unknown argument: {args[i]}");
            return 2;
    }
}

var assembly = Assembly.GetExecutingAssembly();

if (listOnly)
{
    foreach (var test in TestRunner.Discover(assembly, filter))
    {
        Console.WriteLine(test.DisplayName);
    }

    return 0;
}

Console.WriteLine($"SLForge.NextGen.Tests — harness assembly {assembly.GetName().Version}");
Console.WriteLine($"Runtime: {System.Runtime.InteropServices.RuntimeInformation.FrameworkDescription}");
Console.WriteLine();

var summary = TestRunner.RunAll(assembly, Console.Out, filter);

return summary.Success ? 0 : 1;
