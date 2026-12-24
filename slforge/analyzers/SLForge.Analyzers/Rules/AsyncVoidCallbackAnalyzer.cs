using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Diagnostics;

namespace SLForge.Analyzers.Rules;

/// <summary>
/// SLFDEV0007 (PROVEN). An async lambda is converted to Action/Action&lt;T&gt; when passed to
/// an SLForge callback registration, which makes it async void.
/// </summary>
[DiagnosticAnalyzer(LanguageNames.CSharp)]
public sealed class AsyncVoidCallbackAnalyzer : DiagnosticAnalyzer
{
    public override ImmutableArray<DiagnosticDescriptor> SupportedDiagnostics =>
        ImmutableArray.Create(SlfDevRules.AsyncVoidCallback);

    public override void Initialize(AnalysisContext context)
    {
        context.ConfigureGeneratedCodeAnalysis(GeneratedCodeAnalysisFlags.None);
        context.EnableConcurrentExecution();
        context.RegisterSyntaxNodeAction(AnalyzeLambda, SyntaxKind.SimpleLambdaExpression);
        context.RegisterSyntaxNodeAction(AnalyzeLambda, SyntaxKind.ParenthesizedLambdaExpression);
        context.RegisterSyntaxNodeAction(AnalyzeLambda, SyntaxKind.AnonymousMethodExpression);
    }

    private static void AnalyzeLambda(SyntaxNodeAnalysisContext context)
    {
        var lambda = (AnonymousFunctionExpressionSyntax)context.Node;
        if (lambda.AsyncKeyword.IsKind(SyntaxKind.None)) return;

        var lambdaContext = SdkFacts.ClassifyLambda(lambda, context.SemanticModel);
        if (lambdaContext.Role != LambdaRole.Callback) return;

        var converted = context.SemanticModel.GetTypeInfo(lambda).ConvertedType as INamedTypeSymbol;
        if (converted is null) return;
        if (converted.Name != "Action") return;
        if (converted.ContainingNamespace?.ToDisplayString() != "System") return;

        var location = lambda.AsyncKeyword.IsKind(SyntaxKind.None)
            ? lambda.GetLocation()
            : lambda.AsyncKeyword.GetLocation();

        context.ReportDiagnostic(Diagnostic.Create(
            SlfDevRules.AsyncVoidCallback,
            location,
            lambdaContext.Label));
    }
}
