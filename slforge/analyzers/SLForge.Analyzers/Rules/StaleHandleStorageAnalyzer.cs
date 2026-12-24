using System.Collections.Immutable;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Diagnostics;

namespace SLForge.Analyzers.Rules;

/// <summary>
/// SLFDEV0003 (PROVEN). An EntityHandle or a handle-backed SDK facade is stored in static
/// state. Static storage is proven; staleness itself is only a risk.
/// </summary>
[DiagnosticAnalyzer(LanguageNames.CSharp)]
public sealed class StaleHandleStorageAnalyzer : DiagnosticAnalyzer
{
    public override ImmutableArray<DiagnosticDescriptor> SupportedDiagnostics =>
        ImmutableArray.Create(SlfDevRules.StaleHandleStorage);

    public override void Initialize(AnalysisContext context)
    {
        context.ConfigureGeneratedCodeAnalysis(GeneratedCodeAnalysisFlags.None);
        context.EnableConcurrentExecution();
        context.RegisterSyntaxNodeAction(AnalyzeField, SyntaxKind.FieldDeclaration);
        context.RegisterSyntaxNodeAction(AnalyzeProperty, SyntaxKind.PropertyDeclaration);
    }

    private static void AnalyzeField(SyntaxNodeAnalysisContext context)
    {
        var field = (FieldDeclarationSyntax)context.Node;
        if (!field.Modifiers.Any(SyntaxKind.StaticKeyword)) return;

        var type = context.SemanticModel.GetTypeInfo(field.Declaration.Type).Type;
        if (!SdkFacts.IsHandleBackedType(type)) return;

        foreach (var variable in field.Declaration.Variables)
        {
            context.ReportDiagnostic(Diagnostic.Create(
                SlfDevRules.StaleHandleStorage,
                variable.Identifier.GetLocation(),
                variable.Identifier.Text,
                type!.ToDisplayString(SymbolDisplayFormat.MinimallyQualifiedFormat)));
        }
    }

    private static void AnalyzeProperty(SyntaxNodeAnalysisContext context)
    {
        var property = (PropertyDeclarationSyntax)context.Node;
        if (!property.Modifiers.Any(SyntaxKind.StaticKeyword)) return;

        var type = context.SemanticModel.GetTypeInfo(property.Type).Type;
        if (!SdkFacts.IsHandleBackedType(type)) return;

        context.ReportDiagnostic(Diagnostic.Create(
            SlfDevRules.StaleHandleStorage,
            property.Identifier.GetLocation(),
            property.Identifier.Text,
            type!.ToDisplayString(SymbolDisplayFormat.MinimallyQualifiedFormat)));
    }
}
