using System;
using System.Collections.Generic;
using System.Linq;
using Microsoft.CodeAnalysis;
using Xunit;

namespace SLForge.Analyzers.Tests;

public sealed class DiagnosticBehaviorTests
{
    public static IEnumerable<object[]> FixtureCases()
    {
        yield return new object[] { "BlockingInGameCallback", "SLFDEV0001" };
        yield return new object[] { "OwnerThreadAccess", "SLFDEV0002" };
        yield return new object[] { "StaleHandleStorage", "SLFDEV0003" };
        yield return new object[] { "SubscriptionLifetime", "SLFDEV0004" };
        yield return new object[] { "UnsupportedSdkCapability", "SLFDEV0005" };
        yield return new object[] { "RiskyOperationInEventHandler", "SLFDEV0006" };
        yield return new object[] { "AsyncVoidCallback", "SLFDEV0007" };
    }

    [Theory]
    [MemberData(nameof(FixtureCases))]
    public void Fixture_reports_only_its_expected_rule(string fixture, string expectedId)
    {
        var diagnostics = AnalyzerTestHarness.Run(fixture, out _);

        Assert.NotEmpty(diagnostics);
        Assert.All(diagnostics, diagnostic => Assert.Equal(expectedId, diagnostic.Id));
    }

    [Fact]
    public void Each_fixture_reports_exactly_the_marked_diagnostics()
    {
        foreach (var fixture in AnalyzerTestHarness.Fixtures)
        {
            var diagnostics = AnalyzerTestHarness.Run(fixture, out _);
            var markers = AnalyzerTestHarness.ReadMarkers(fixture);

            var reported = diagnostics
                .Select(d => (AnalyzerTestHarness.DiagnosticLine(d), d.Id))
                .ToHashSet();

            foreach (var marker in markers)
            {
                Assert.True(
                    reported.Contains((marker.Line, marker.Id)),
                    fixture + ": expected " + marker.Id + " on line " + marker.Line + " but it was not reported");
            }

            foreach (var item in reported)
            {
                Assert.True(
                    markers.Any(m => m.Line == item.Item1 && m.Id == item.Item2),
                    fixture + ": unexpected " + item.Item2 + " on line " + item.Item1);
            }
        }
    }

    [Fact]
    public void Clean_fixture_has_no_diagnostics()
    {
        var diagnostics = AnalyzerTestHarness.Run("CleanPlugin", out _);
        Assert.Empty(diagnostics);
    }

    [Fact]
    public void Fixtures_other_than_the_unsupported_capability_fixture_compile_against_the_current_sdk()
    {
        foreach (var fixture in AnalyzerTestHarness.Fixtures)
        {
            if (fixture == "UnsupportedSdkCapability")
                continue;

            AnalyzerTestHarness.Run(fixture, out var compilation);
            var errors = compilation.GetDiagnostics()
                .Where(d => d.Severity == DiagnosticSeverity.Error)
                .ToArray();

            Assert.True(
                errors.Length == 0,
                fixture + " failed to compile:\n" + string.Join("\n", errors.Select(e => e.ToString())));
        }
    }

    [Fact]
    public void Unsupported_capability_fixture_binds_to_unresolved_sdk_names()
    {
        AnalyzerTestHarness.Run("UnsupportedSdkCapability", out var compilation);
        var errors = compilation.GetDiagnostics()
            .Where(d => d.Severity == DiagnosticSeverity.Error)
            .ToArray();

        Assert.NotEmpty(errors);
        Assert.Contains(errors, e => e.Id == "CS0103" || e.Id == "CS0117" || e.Id == "CS1061");
    }
}
