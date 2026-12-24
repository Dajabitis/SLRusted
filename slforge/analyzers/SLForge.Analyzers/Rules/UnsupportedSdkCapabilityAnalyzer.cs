using System.Collections.Immutable;
using System.Linq;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;
using Microsoft.CodeAnalysis.Diagnostics;

namespace SLForge.Analyzers.Rules;

/// <summary>
/// SLFDEV0005 (HEURISTIC). An identifier names a capability the managed SDK does not
/// expose (currently the PROPOSED custom-roles extension point).
/// </summary>
[DiagnosticAnalyzer(LanguageNames.CSharp)]
public sealed class UnsupportedSdkCapabilityAnalyzer : DiagnosticAnalyzer
{
    public override ImmutableArray<DiagnosticDescriptor> SupportedDiagnostics =>
        ImmutableArray.Create(SlfDevRules.UnsupportedSdkCapability);

    public override void Initialize(AnalysisContext context)
    {
        context.ConfigureGeneratedCodeAnalysis(GeneratedCodeAnalysisFlags.None);
        context.EnableConcurrentExecution();
        context.RegisterSyntaxNodeAction(AnalyzeIdentifier, SyntaxKind.IdentifierName);
    }

    private static void AnalyzeIdentifier(SyntaxNodeAnalysisContext context)
    {
        var identifier = (IdentifierNameSyntax)context.Node;
        var name = identifier.Identifier.Text;
        if (!SdkFacts.IsKnownUnsupportedName(name)) return;

        var info = context.SemanticModel.GetSymbolInfo(identifier);
        if (info.Symbol is not null && info.Symbol is not IErrorTypeSymbol)
        {
            // A real, resolved symbol with this name (for example a user type). Do not guess.
            return;
        }

        if (!IsSdkRelated(identifier, context.SemanticModel)) return;

        context.ReportDiagnostic(Diagnostic.Create(
            SlfDevRules.UnsupportedSdkCapability,
            identifier.GetLocation(),
            name));
    }

    private static bool IsSdkRelated(IdentifierNameSyntax identifier, SemanticModel model)
    {
        foreach (var ancestor in identifier.Ancestors())
        {
            if (ancestor is UsingDirectiveSyntax usingDirective)
            {
                var written = usingDirective.Name?.ToString() ?? string.Empty;
                return written.Contains("SLForge.SDK");
            }

            if (ancestor is TypeDeclarationSyntax typeDeclaration)
            {
                var type = model.GetDeclaredSymbol(typeDeclaration);
                return SdkFacts.DerivesFromPlugin(type);
            }
        }

        return false;
    }
}
