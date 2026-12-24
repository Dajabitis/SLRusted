using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Diagnostics;

namespace SLForge.Analyzers.Rules;

/// <summary>
/// SLFDEV0006 (PROVEN). A synchronous file, process or process-exit side effect is
/// invoked inside an SLForge event subscription handler.
/// </summary>
[DiagnosticAnalyzer(LanguageNames.CSharp)]
public sealed class RiskyOperationInEventHandlerAnalyzer : DiagnosticAnalyzer
{
    public override ImmutableArray<DiagnosticDescriptor> SupportedDiagnostics =>
        ImmutableArray.Create(SlfDevRules.RiskyOperationInEventHandler);

    public override void Initialize(AnalysisContext context)
    {
        context.ConfigureGeneratedCodeAnalysis(GeneratedCodeAnalysisFlags.None);
        context.EnableConcurrentExecution();
        context.RegisterSyntaxNodeAction(AnalyzeInvocation, SyntaxKind.InvocationExpression);
    }

    private static void AnalyzeInvocation(SyntaxNodeAnalysisContext context)
    {
        var invocation = (InvocationExpressionSyntax)context.Node;
        var method = context.SemanticModel.GetSymbolInfo(invocation).Symbol as IMethodSymbol;
        if (method is null) return;
        if (!SdkFacts.IsRiskyEventHandlerOperation(method, out var display)) return;

        if (!SdkFacts.TryGetCallbackContext(invocation, context.SemanticModel, out var kind, out _))
            return;
        if (kind != CallbackKind.EventHandler) return;

        context.ReportDiagnostic(Diagnostic.Create(
            SlfDevRules.RiskyOperationInEventHandler,
            invocation.GetLocation(),
            display));
    }
}
