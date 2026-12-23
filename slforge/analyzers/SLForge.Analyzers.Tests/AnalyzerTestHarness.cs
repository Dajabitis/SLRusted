using System;
using System.Collections.Generic;
using System.Collections.Immutable;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.Diagnostics;
using SLForge.Analyzers.Rules;

namespace SLForge.Analyzers.Tests;

/// <summary>
/// Compiles a fixture against the real SLForge.SDK metadata reference and runs all seven
/// analyzers. Expectation markers ("// EXPECT: SLFDEV0001") in the fixture sources are the
/// test contract, so adding or moving a diagnostic requires updating the marker.
/// </summary>
internal static class AnalyzerTestHarness
{
    public static readonly ImmutableArray<string> Fixtures = ImmutableArray.Create(
        "BlockingInGameCallback",
        "OwnerThreadAccess",
        "StaleHandleStorage",
        "SubscriptionLifetime",
        "UnsupportedSdkCapability",
        "RiskyOperationInEventHandler",
        "AsyncVoidCallback",
        "CleanPlugin");

    private static readonly Regex MarkerPattern =
        new Regex(@"//\s*EXPECT:\s*(SLFDEV\d{4})", RegexOptions.Compiled | RegexOptions.CultureInvariant);

    private static readonly Lazy<ImmutableArray<MetadataReference>> Metadata =
        new Lazy<ImmutableArray<MetadataReference>>(LoadMetadata, System.Threading.LazyThreadSafetyMode.ExecutionAndPublication);

    private static readonly ImmutableArray<DiagnosticAnalyzer> Analyzers = ImmutableArray.Create<DiagnosticAnalyzer>(
        new BlockingInGameCallbackAnalyzer(),
        new OwnerThreadAccessAnalyzer(),
        new StaleHandleStorageAnalyzer(),
        new SubscriptionLifetimeAnalyzer(),
        new UnsupportedSdkCapabilityAnalyzer(),
        new RiskyOperationInEventHandlerAnalyzer(),
        new AsyncVoidCallbackAnalyzer());

    public static ImmutableArray<Diagnostic> Run(string fixtureName, out Compilation compilation)
    {
        var path = FixturePath(fixtureName);
        var text = File.ReadAllText(path);
        var tree = CSharpSyntaxTree.ParseText(
            text,
            new CSharpParseOptions(LanguageVersion.Latest, preprocessorSymbols: new[] { "SLFORGE_ANALYZER_FIXTURE" }),
            path: path,
            encoding: System.Text.Encoding.UTF8);

        var options = new CSharpCompilationOptions(OutputKind.DynamicallyLinkedLibrary)
            .WithNullableContextOptions(NullableContextOptions.Enable)
            .WithConcurrentBuild(false);

        compilation = CSharpCompilation.Create(
            "Fixture_" + fixtureName,
            new[] { tree },
            Metadata.Value,
            options);

        var withAnalyzers = compilation.WithAnalyzers(
            Analyzers,
            new CompilationWithAnalyzersOptions(
                new AnalyzerOptions(ImmutableArray<AdditionalText>.Empty),
                onAnalyzerException: (exception, analyzer, diagnostic) =>
                    throw new InvalidOperationException(
                        "Analyzer " + analyzer.GetType().Name + " failed on fixture " + fixtureName +
                        " (" + diagnostic.Id + ").",
                        exception),
                concurrentAnalysis: false,
                logAnalyzerExecutionTime: false));

        var diagnostics = withAnalyzers.GetAnalyzerDiagnosticsAsync().GetAwaiter().GetResult();

        return diagnostics
            .Where(d => d.Id.StartsWith("SLFDEV", StringComparison.Ordinal))
            .OrderBy(d => d.Location.SourceSpan.Start)
            .ThenBy(d => d.Id, StringComparer.Ordinal)
            .ToImmutableArray();
    }

    public static IReadOnlyList<FixtureMarker> ReadMarkers(string fixtureName)
    {
        var lines = File.ReadAllLines(FixturePath(fixtureName));
        var markers = new List<FixtureMarker>();
        for (var i = 0; i < lines.Length; i++)
        {
            foreach (Match match in MarkerPattern.Matches(lines[i]))
            {
                markers.Add(new FixtureMarker(i + 1, match.Groups[1].Value));
            }
        }

        return markers;
    }

    public static string FixturePath(string fixtureName) =>
        Path.Combine(AppContext.BaseDirectory, "Fixtures", fixtureName + ".cs");

    public static int DiagnosticLine(Diagnostic diagnostic) =>
        diagnostic.Location.GetLineSpan().StartLinePosition.Line + 1;

    private static ImmutableArray<MetadataReference> LoadMetadata()
    {
        var tpa = AppContext.GetData("TRUSTED_PLATFORM_ASSEMBLIES") as string;
        if (string.IsNullOrEmpty(tpa))
            throw new InvalidOperationException("TRUSTED_PLATFORM_ASSEMBLIES is unavailable; cannot build the analyzer test compilation.");

        var references = new List<MetadataReference>();
        foreach (var path in tpa!.Split(Path.PathSeparator))
        {
            if (!string.IsNullOrEmpty(path) && File.Exists(path))
                references.Add(MetadataReference.CreateFromFile(path));
        }

        references.Add(MetadataReference.CreateFromFile(typeof(SLForge.SDK.Plugin.Plugin).Assembly.Location));
        return references.ToImmutableArray();
    }

    internal readonly struct FixtureMarker
    {
        public FixtureMarker(int line, string id)
        {
            Line = line;
            Id = id;
        }

        public int Line { get; }
        public string Id { get; }
    }
}
