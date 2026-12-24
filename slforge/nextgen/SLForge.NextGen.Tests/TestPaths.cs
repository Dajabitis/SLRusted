namespace SLForge.NextGen.Tests;

/// <summary>
/// Locates the repository root from the test assembly location so static
/// contract-parity checks can read the checked-in contract sources without a
/// build-time path baked into the binary.
/// </summary>
internal static class TestPaths
{
    private static readonly Lazy<string> RepositoryRoot = new(FindRepositoryRoot);

    public static string RepoRoot => RepositoryRoot.Value;

    private static string FindRepositoryRoot()
    {
        // bin/Release/net10.0 -> tests project -> nextgen -> slforge -> repo root.
        var candidates = new List<string>();
        var start = new DirectoryInfo(AppContext.BaseDirectory);
        for (var current = start; current is not null; current = current.Parent)
        {
            candidates.Add(current.FullName);
        }

        candidates.Add(Directory.GetCurrentDirectory());

        foreach (var candidate in candidates)
        {
            if (File.Exists(Path.Combine(candidate, "slforge", "nextgen", "contracts", "events.v3.json")) &&
                Directory.Exists(Path.Combine(candidate, "crates")))
            {
                return candidate;
            }
        }

        throw new InvalidOperationException(
            "Could not locate the repository root (looked for slforge/nextgen/contracts/events.v3.json " +
            $"above '{AppContext.BaseDirectory}' and in the current directory). " +
            "Run the test harness from the repository checkout; contract-parity tests require the source tree.");
    }

    public static bool TryRepoRoot(out string root)
    {
        try
        {
            root = RepoRoot;
            return true;
        }
        catch (InvalidOperationException)
        {
            root = string.Empty;
            return false;
        }
    }

    public static string ReadRequired(string relativePath)
    {
        var path = Path.Combine(RepoRoot, relativePath);
        if (!File.Exists(path))
        {
            throw new FileNotFoundException(
                $"Required repository file is missing: {relativePath}", path);
        }

        return File.ReadAllText(path);
    }
}
