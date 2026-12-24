namespace SLForge.LabApi.Scanner;

/// <summary>The scans as Markdown.</summary>
internal sealed class Report(IReadOnlyList<PluginScan> scans, GameAssemblies? game, GameAssemblies? provided, bool members, int top)
{
    private bool Missing(Need need) => provided?.Has(need) != true;

    /// <summary>LabAPI, Unity, or the game itself.</summary>
    private static string LayerOf(string assembly) => assembly switch
    {
        "LabApi" or "CommandSystem.Core" => "LabAPI",
        _ when assembly.StartsWith("Unity", StringComparison.Ordinal) => "Unity",
        _ => "Game",
    };

    private int Count(PluginScan scan, string layer) =>
        scan.Needs.Count(n => n.Member != null && LayerOf(n.Assembly) == layer && Missing(n));

    /// <summary>How deep into the game it reaches, easiest first.</summary>
    private (int Order, string Text) LevelOf(PluginScan scan)
    {
        if (scan.Patches.Any(p => p.IsTranspiler))
            return (4, "transpilers");
        if (scan.Patches.Count > 0 || scan.PatchesByHand)
            return (3, "patches");
        if (Count(scan, "Game") > 0)
            return (2, "game classes");
        return (1, "LabAPI only");
    }

    public void Write(TextWriter to)
    {
        to.WriteLine($"# LabAPI plugins: {scans.Count} scanned\n");
        to.WriteLine("Members a bridge still has to provide, by what they belong to.\n");
        to.WriteLine("| Plugin | Reaches | LabAPI | Unity | Game | Events | Commands | Patches | Components |");
        to.WriteLine("|---|---|--:|--:|--:|--:|--:|--:|--:|");
        IOrderedEnumerable<PluginScan> ordered = scans
            .OrderBy(s => LevelOf(s).Order)
            .ThenBy(s => s.Needs.Count(n => n.Member != null && Missing(n)))
            .ThenBy(s => s.Name, StringComparer.Ordinal);
        foreach (PluginScan scan in ordered)
        {
            string patches = scan.PatchesByHand ? $"{scan.Patches.Count}+" : $"{scan.Patches.Count}";
            to.WriteLine($"| {scan.Name} | {LevelOf(scan).Text} | {Count(scan, "LabAPI")} | {Count(scan, "Unity")} | {Count(scan, "Game")} | {scan.Events.Count} | {scan.Commands.Count} | {patches} | {scan.Behaviours.Count} |");
        }
        if (scans.Any(s => s.PatchesByHand))
            to.WriteLine("\n`+`: it also picks patches while running, which a scan cannot list.");

        var events = scans.SelectMany(s => s.Events.Select(e => (Name: e, Scan: s))).ToList();
        WriteRanking(to, "Events SLForge has something like", "Event",
            events.Where(e => LabApiEvents.InSlForge(e.Name) != null).Select(e => ($"{e.Name} -> {LabApiEvents.InSlForge(e.Name)}", e.Scan)), int.MaxValue);
        WriteRanking(to, "Events without one", "Event", events.Where(e => LabApiEvents.InSlForge(e.Name) == null), int.MaxValue);
        WriteRanking(to, "Patched methods", "Method",
            scans.SelectMany(s => s.Patches.Select(p => ($"{p.Target}{(p.IsTranspiler ? " **transpiler**" : "")}{(p.SkipsOriginal ? " (can replace it)" : "")}", s))), int.MaxValue);
        foreach (string layer in new[] { "LabAPI", "Game", "Unity" })
        {
            WriteRanking(to, $"{layer} types", "Type",
                scans.SelectMany(s => s.Needs.Where(n => LayerOf(n.Assembly) == layer && Missing(n)).Select(n => (n.Type, s)).Distinct()), top);
        }
        WriteRanking(to, "Other libraries", "Assembly", scans.SelectMany(s => s.Libraries.Select(l => (l, s))), int.MaxValue);
        WriteStale(to);
        if (members)
            WriteMembers(to);
    }

    private static void WriteRanking(TextWriter to, string title, string column, IEnumerable<(string Name, PluginScan Scan)> uses, int limit)
    {
        var ranked = uses.GroupBy(u => u.Name, u => u.Scan.Name)
            .Select(g => (Name: g.Key, Plugins: g.Distinct().Order(StringComparer.Ordinal).ToList()))
            .OrderByDescending(g => g.Plugins.Count).ThenBy(g => g.Name, StringComparer.Ordinal).ToList();
        if (ranked.Count == 0)
            return;
        to.WriteLine($"\n## {title}: {ranked.Count}\n");
        to.WriteLine($"| {column} | Plugins | |\n|---|--:|---|");
        foreach (var (name, plugins) in ranked.Take(limit))
        {
            string list = plugins.Count > 5 ? $"{string.Join(", ", plugins.Take(5))}, ..." : string.Join(", ", plugins);
            to.WriteLine($"| {name.Replace("`", "\\`").Replace("|", "\\|")} | {plugins.Count} | {list} |");
        }
        if (ranked.Count > limit)
            to.WriteLine($"\n{ranked.Count - limit} more; `--top` lists them.");
    }

    /// <summary>What even the original server would not find.</summary>
    private void WriteStale(TextWriter to)
    {
        if (game == null)
            return;
        var stale = scans.Select(s => (s.Name, Gone: s.Needs.Where(n => !game.Has(n)).ToList())).Where(s => s.Gone.Count > 0).ToList();
        if (stale.Count == 0)
            return;
        to.WriteLine("\n## Not in the installed game\n\nBuilt for another version; the original server would fail here too.\n");
        foreach (var (name, gone) in stale)
        {
            string list = string.Join(", ", gone.Take(12));
            to.WriteLine($"- **{name}** ({gone.Count}): {list}{(gone.Count > 12 ? ", ..." : "")}");
        }
    }

    private void WriteMembers(TextWriter to)
    {
        foreach (PluginScan scan in scans)
        {
            to.WriteLine($"\n## {scan.Name}\n\nEntry point: {scan.EntryPoint ?? "none"}\n");
            foreach (var type in scan.Needs.Where(Missing).GroupBy(n => (n.Assembly, n.Type)))
                to.WriteLine($"- [{type.Key.Assembly}] {type.Key.Type}: {string.Join(", ", type.Where(n => n.Member != null).Select(n => n.Member))}");
            foreach (Patch patch in scan.Patches)
                to.WriteLine($"- patch {patch.Target}: {string.Join(", ", patch.Kinds)} in {patch.Where}");
        }
    }
}
