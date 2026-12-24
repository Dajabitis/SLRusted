using System.Collections.Generic;
using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Diagnostics;

namespace SLForge.Analyzers.Rules;

/// <summary>
/// SLFDEV0002 (HEURISTIC). Live feature/world SDK members are referenced inside an explicit
/// worker offload (Task.Run and similar). Threading context is inferred, not proven.
/// </summary>
[DiagnosticAnalyzer(LanguageNames.CSharp)]
public sealed class OwnerThreadAccessAnalyzer : DiagnosticAnalyzer
{
    public override ImmutableArray<DiagnosticDescriptor> SupportedDiagnostics =>
        ImmutableArray.Create(SlfDevRules.OwnerThreadAccess);

    public override void Initialize(AnalysisContext context)
    {
        context.ConfigureGeneratedCodeAnalysis(GeneratedCodeAnalysisFlags.None);
        context.EnableConcurrentExecution();
        context.RegisterSemanticModelAction(AnalyzeModel);
    }

    private static void AnalyzeModel(SemanticModelAnalysisContext context)
    {
        var model = context.SemanticModel;
        var root = model.SyntaxTree.GetRoot(context.CancellationToken);
        var candidates = new List<Candidate>();

        foreach (var node in root.DescendantNodes())
        {
            string display;
            if (node is InvocationExpressionSyntax invocation)
            {
                var method = model.GetSymbolInfo(invocation).Symbol as IMethodSymbol;
                if (method is null || !SdkFacts.IsLiveSdkType(method.ContainingType))
                    continue;

                display = method.ContainingType.Name + "." + method.Name;
            }
            else if (node is MemberAccessExpressionSyntax access)
            {
                var symbol = model.GetSymbolInfo(access).Symbol;
                if (symbol is IMethodSymbol)
                    continue;

                ITypeSymbol? containing = null;
                if (symbol is IPropertySymbol property) containing = property.ContainingType;
                else if (symbol is IFieldSymbol field) containing = field.ContainingType;

                if (!SdkFacts.IsLiveSdkType(containing))
                    continue;

                display = containing!.Name + "." + access.Name.Identifier.Text;
            }
            else
            {
                continue;
            }

            if (!SdkFacts.IsInOffloadContext(node, model, out var offload))
                continue;

            candidates.Add(new Candidate(node, display, offload));
        }

        // One report per source line. Nested access such as player.Stats.Health yields
        // several matching nodes; reporting the first keeps the output readable.
        candidates.Sort((left, right) => left.Node.SpanStart.CompareTo(right.Node.SpanStart));
        var reportedLines = new HashSet<int>();
        foreach (var candidate in candidates)
        {
            var line = model.SyntaxTree.GetLineSpan(candidate.Node.Span).StartLinePosition.Line;
            if (!reportedLines.Add(line))
                continue;

            context.ReportDiagnostic(Diagnostic.Create(
                SlfDevRules.OwnerThreadAccess,
                candidate.Node.GetLocation(),
                candidate.Display,
                candidate.Offload));
        }
    }

    private readonly struct Candidate
    {
        public Candidate(SyntaxNode node, string display, string offload)
        {
            Node = node;
            Display = display;
            Offload = offload;
        }

        public SyntaxNode Node { get; }
        public string Display { get; }
        public string Offload { get; }
    }
}
