using System.Text;
using SLForge.LabApi.Scanner;

const string usage = """
    Lists what LabAPI plugins need from the game. Plugins are only read, never run.

    labapi-scan <plugin.dll or folder>... [options]
      --game <folder>      The game's Managed folder: also names what the installed game lacks
      --provided <folder>  Our stand-in assemblies: what they have is not listed as missing
      --members            Every member of every plugin, not only counts
      --top <number>       How many of the most wanted types to list (default 40)
    """;

List<string> inputs = [];
GameAssemblies? game = null, provided = null;
bool members = false;
int top = 40;
try
{
    for (int i = 0; i < args.Length; i++)
    {
        string Value() => ++i < args.Length ? args[i] : throw new ArgumentException($"{args[i - 1]} needs a value");
        switch (args[i])
        {
            case "--game": game = GameAssemblies.Read(Value()); break;
            case "--provided": provided = GameAssemblies.Read(Value()); break;
            case "--members": members = true; break;
            case "--top": top = int.Parse(Value()); break;
            case var option when option.StartsWith('-'): throw new ArgumentException($"unknown option {option}");
            default: inputs.Add(args[i]); break;
        }
    }
    if (inputs.Count == 0)
        throw new ArgumentException("no plugin given");
}
catch (Exception e) when (e is ArgumentException or FormatException or IOException)
{
    Console.Error.WriteLine($"{e.Message}\n\n{usage}");
    return 2;
}

List<PluginScan> scans = [];
bool failed = false;
IEnumerable<string> files = inputs.SelectMany<string, string>(input =>
    Directory.Exists(input) ? Directory.EnumerateFiles(input, "*.dll").Order(StringComparer.Ordinal) : [input]);
foreach (string file in files)
{
    try
    {
        PluginScan? scan = PluginScan.Read(file);
        if (scan == null)
            Console.Error.WriteLine($"{file}: not a .NET assembly, skipped");
        // A library that never touches the game needs nothing from us.
        else if (scan.Needs.Count > 0)
            scans.Add(scan);
    }
    catch (Exception e) when (e is IOException or BadImageFormatException or UnauthorizedAccessException)
    {
        Console.Error.WriteLine($"{file}: {e.Message}");
        failed = true;
    }
}
Console.OutputEncoding = Encoding.UTF8;
new Report(scans, game, provided, members, top).Write(Console.Out);
return failed ? 1 : 0;
