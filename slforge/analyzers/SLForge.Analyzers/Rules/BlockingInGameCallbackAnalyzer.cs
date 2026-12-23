using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Diagnostics;

namespace SLForge.Analyzers.Rules;

/// <summary>
/// SLFDEV0001 (PROVEN). A blocking wait API is invoked inside an SLForge callback whose
/// registration is visible in the same compilation unit.
/// </summary>
[DiagnosticAnalyzer(LanguageNames.CSharp)]
public sealed class BlockingInGameCallbackAnalyzer : DiagnosticAnalyzer
{
    public override ImmutableArray<DiagnosticDescriptor> SupportedDiagnostics =>
        ImmutableArray.Create(SlfDevRules.BlockingInGameCallback);

    public override void Initialize(AnalysisContext context)
    {
        context.ConfigureGeneratedCodeAnalysis(GeneratedCodeAnalysisFlags.None);
        context.EnableConcurrentExecution();
        context.RegisterSyntaxNodeAction(AnalyzeInvocation, SyntaxKind.InvocationExpression);
        context.RegisterSyntaxNodeAction(AnalyzeMemberAccess, SyntaxKind.SimpleMemberAccessExpression);
    }

    private static void AnalyzeInvocation(SyntaxNodeAnalysisContext context)
    {
        var invocation = (InvocationExpressionSyntax)context.Node;
        if (!SdkFacts.TryGetBlockingInvocation(invocation, context.SemanticModel, out var display))
            return;

        ReportIfInCallback(context, invocation, display);
    }

    private static void AnalyzeMemberAccess(SyntaxNodeAnalysisContext context)
    {
        var access = (MemberAccessExpressionSyntax)context.Node;
        if (!SdkFacts.TryGetBlockingResult(access, context.SemanticModel, out var display))
            return;

        ReportIfInCallback(context, access, display);
    }

    private static void ReportIfInCallback(SyntaxNodeAnalysisContext context, SyntaxNode node, string display)
    {
        if (!SdkFacts.TryGetCallbackContext(node, context.SemanticModel, out _, out var label))
            return;

        context.ReportDiagnostic(Diagnostic.Create(
            SlfDevRules.BlockingInGameCallback,
            node.GetLocation(),
            display,
            label));
    }
}
