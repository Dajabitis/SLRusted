using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Diagnostics;

namespace SLForge.Analyzers.Rules;

/// <summary>
/// SLFDEV0004 (PROVEN). An event subscription is created inside a loop or a callback, so
/// repeated execution accumulates handlers in one plugin generation.
/// </summary>
[DiagnosticAnalyzer(LanguageNames.CSharp)]
public sealed class SubscriptionLifetimeAnalyzer : DiagnosticAnalyzer
{
    public override ImmutableArray<DiagnosticDescriptor> SupportedDiagnostics =>
        ImmutableArray.Create(SlfDevRules.SubscriptionLifetime);

    public override void Initialize(AnalysisContext context)
    {
        context.ConfigureGeneratedCodeAnalysis(GeneratedCodeAnalysisFlags.None);
        context.EnableConcurrentExecution();
        context.RegisterSyntaxNodeAction(AnalyzeInvocation, SyntaxKind.InvocationExpression);
    }

    private static void AnalyzeInvocation(SyntaxNodeAnalysisContext context)
    {
        var invocation = (InvocationExpressionSyntax)context.Node;
        if (!SdkFacts.IsEventSubscriptionInvocation(invocation, context.SemanticModel, out var subscription))
            return;

        string reason;
        if (SdkFacts.IsLoop(invocation))
        {
            reason = "inside a loop";
        }
        else if (SdkFacts.TryGetCallbackContext(invocation, context.SemanticModel, out var kind, out var callback) &&
                 kind != CallbackKind.Lifecycle)
        {
            reason = "inside callback '" + callback + "'";
        }
        else
        {
            return;
        }

        context.ReportDiagnostic(Diagnostic.Create(
            SlfDevRules.SubscriptionLifetime,
            invocation.GetLocation(),
            subscription,
            reason));
    }
}
