using System;
using System.IO;
using System.Linq;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.Diagnostics;
using SLForge.Analyzers.Rules;
using Xunit;

namespace SLForge.Analyzers.Tests;

public sealed class DiagnosticContractTests
{
    private static readonly (string Id, string Classification)[] Expected =
    {
        ("SLFDEV0001", "PROVEN"),
        ("SLFDEV0002", "HEURISTIC"),
        ("SLFDEV0003", "PROVEN"),
        ("SLFDEV0004", "PROVEN"),
        ("SLFDEV0005", "HEURISTIC"),
        ("SLFDEV0006", "PROVEN"),
        ("SLFDEV0007", "PROVEN"),
    };

    [Fact]
    public void Catalog_has_exactly_the_documented_ids()
    {
        Assert.Equal(
            Expected.Select(e => e.Id),
            SlfDevRules.All.Select(d => d.Id));
    }

    [Fact]
    public void Descriptors_have_title_message_category_severity_and_help_link()
    {
        foreach (var rule in SlfDevRules.All)
        {
            Assert.False(string.IsNullOrWhiteSpace(rule.Title.ToString()), rule.Id + " title");
            Assert.False(string.IsNullOrWhiteSpace(rule.MessageFormat.ToString()), rule.Id + " message");
            Assert.False(string.IsNullOrWhiteSpace(rule.Category), rule.Id + " category");
            Assert.Equal(DiagnosticSeverity.Warning, rule.DefaultSeverity);
            Assert.True(rule.IsEnabledByDefault);
            Assert.Equal(
                "https://github.com/klo344343/SLRusted/blob/feature/slforge-dx/slforge/analyzers/docs/rules/" + rule.Id + ".md",
                rule.HelpLinkUri);
        }
    }

    [Fact]
    public void Every_descriptor_has_exactly_one_classification_tag()
    {
        foreach (var rule in SlfDevRules.All)
        {
            var hasProven = rule.CustomTags.Contains(SlfDevRules.Proven);
            var hasHeuristic = rule.CustomTags.Contains(SlfDevRules.Heuristic);
            Assert.True(hasProven ^ hasHeuristic, rule.Id + " must carry exactly one classification tag");
        }
    }

    [Fact]
    public void Classifications_match_the_documented_policy()
    {
        foreach (var (id, classification) in Expected)
        {
            var rule = SlfDevRules.All.Single(r => r.Id == id);
            Assert.Contains(classification, rule.CustomTags);
        }
    }

    [Fact]
    public void Each_descriptor_is_owned_by_exactly_one_analyzer()
    {
        var analyzers = typeof(SlfDevRules).Assembly
            .GetTypes()
            .Where(t => typeof(DiagnosticAnalyzer).IsAssignableFrom(t) && !t.IsAbstract)
            .Select(t => (DiagnosticAnalyzer)Activator.CreateInstance(t)!)
            .ToArray();

        var supported = analyzers
            .SelectMany(a => a.SupportedDiagnostics)
            .Select(d => d.Id)
            .OrderBy(id => id, StringComparer.Ordinal)
            .ToArray();

        Assert.Equal(
            SlfDevRules.All.Select(d => d.Id).OrderBy(id => id, StringComparer.Ordinal),
            supported);
    }

    [Fact]
    public void Help_link_targets_exist_in_this_source_tree_and_match_classification()
    {
        var rulesDirectory = FindRulesDirectory();
        Assert.NotNull(rulesDirectory);

        foreach (var rule in SlfDevRules.All)
        {
            var path = Path.Combine(rulesDirectory!, rule.Id + ".md");
            Assert.True(File.Exists(path), "Missing rule documentation: " + path);

            var content = File.ReadAllText(path);
            var classification = rule.CustomTags.Contains(SlfDevRules.Proven)
                ? SlfDevRules.Proven
                : SlfDevRules.Heuristic;
            Assert.Contains("**Classification:** " + classification, content);
            Assert.Contains("`" + rule.Id + "`", content);
        }
    }

    private static string? FindRulesDirectory()
    {
        var directory = new DirectoryInfo(AppContext.BaseDirectory);
        while (directory != null)
        {
            var candidate = Path.Combine(directory.FullName, "docs", "rules");
            if (Directory.Exists(candidate))
                return candidate;
            directory = directory.Parent;
        }

        return null;
    }
}
