using System;
using System.Linq;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.CSharp.Syntax;

namespace SLForge.Analyzers;

internal enum CallbackKind
{
    None = 0,
    EventHandler,
    Lifecycle,
    OwnerWork,
    CommandHandler,
    PatchHandler,
}

internal enum LambdaRole
{
    Unknown = 0,
    Callback,
    Offload,
}

internal readonly struct LambdaContext
{
    public LambdaContext(LambdaRole role, CallbackKind kind, string label)
    {
        Role = role;
        Kind = kind;
        Label = label;
    }

    public LambdaRole Role { get; }
    public CallbackKind Kind { get; }
    public string Label { get; }
}

/// <summary>
/// Fact helpers that resolve the real SDK surface from symbols. The analyzer deliberately
/// has no compile-time reference to SLForge.SDK: it recognises the SDK by metadata names so
/// it can run against any host build that uses the documented 2.0 contract.
/// </summary>
internal static class SdkFacts
{
    private const string EventsNamespace = "SLForge.SDK.Events";
    private const string PluginNamespace = "SLForge.SDK.Plugin";
    private const string FeaturesNamespace = "SLForge.SDK.Features";
    private const string WorldNamespace = "SLForge.SDK.World";

    private static readonly string[] KnownUnsupportedNames =
    {
        "CustomRole",
        "CustomRoles",
        "ICustomRole",
        "CustomRoleRegistry",
        "RoleRegistry",
        "IRoleRegistry",
        "CustomRoleService",
        "RegisterCustomRole",
    };

    private static readonly string[] LifecycleMethodNames =
    {
        "OnEnabled",
        "OnDisabled",
        "OnPluginEnabled",
        "OnRegister",
        "OnUnregister",
    };

    public static bool IsKnownUnsupportedName(string name)
    {
        for (var i = 0; i < KnownUnsupportedNames.Length; i++)
        {
            if (string.Equals(KnownUnsupportedNames[i], name, StringComparison.Ordinal))
                return true;
        }

        return false;
    }

    /// <summary>
    /// Recognises EntityHandle and SDK facades that carry an EntityHandle (Player, Item,
    /// GameObject, Door, Pickup, Room, AbstractToy, and similar handle-backed structs).
    /// </summary>
    public static bool IsHandleBackedType(ITypeSymbol? type)
    {
        if (type is null) return false;

        // Player/EntityHandle are structs, so `Player?` is Nullable<Player> and its
        // OriginalDefinition would otherwise be System.Nullable<T>.
        if (type is INamedTypeSymbol { OriginalDefinition.SpecialType: SpecialType.System_Nullable_T } nullable &&
            nullable.TypeArguments.Length == 1)
        {
            type = nullable.TypeArguments[0];
        }

        var definition = type.OriginalDefinition;
        var ns = definition.ContainingNamespace?.ToDisplayString() ?? string.Empty;
        if (!ns.StartsWith("SLForge.SDK", StringComparison.Ordinal)) return false;

        if (definition.Name == "EntityHandle" && ns == "SLForge.SDK") return true;

        foreach (var member in definition.GetMembers("Handle"))
        {
            if (member is IPropertySymbol property &&
                property.Type.Name == "EntityHandle" &&
                property.Type.ContainingNamespace?.ToDisplayString() == "SLForge.SDK")
            {
                return true;
            }
        }

        return false;
    }

    /// <summary>True for the live feature/world facade namespaces; pure snapshots are excluded.</summary>
    public static bool IsLiveSdkType(ITypeSymbol? type)
    {
        if (type is null) return false;
        if (type.TypeKind == TypeKind.Enum) return false;

        var definition = type.OriginalDefinition;
        var ns = definition.ContainingNamespace?.ToDisplayString() ?? string.Empty;
        var isFeatures = ns.StartsWith(FeaturesNamespace, StringComparison.Ordinal);
        var isWorld = ns.StartsWith(WorldNamespace, StringComparison.Ordinal);
        if (!isFeatures && !isWorld) return false;

        // Value snapshots and identities are safe to read off the owner thread.
        var name = definition.Name;
        return !(name.EndsWith("Snapshot", StringComparison.Ordinal) ||
                 name.EndsWith("Identity", StringComparison.Ordinal) ||
                 name.EndsWith("Entry", StringComparison.Ordinal) ||
                 name.EndsWith("Loadout", StringComparison.Ordinal) ||
                 name.EndsWith("Views", StringComparison.Ordinal) ||
                 name.EndsWith("Reads", StringComparison.Ordinal));
    }

    public static bool DerivesFromPlugin(ITypeSymbol? type)
    {
        for (var current = type; current != null; current = current.BaseType)
        {
            if (current.Name == "Plugin" &&
                current.ContainingNamespace?.ToDisplayString() == PluginNamespace)
            {
                return true;
            }
        }

        return false;
    }

    /// <summary>Classifies a lambda passed as an argument to a known SDK callback or offload API.</summary>
    public static LambdaContext ClassifyLambda(AnonymousFunctionExpressionSyntax lambda, SemanticModel model)
    {
        if (TryGetInvocationForLambda(lambda, out var invocation) && invocation is not null)
        {
            var method = model.GetSymbolInfo(invocation).Symbol as IMethodSymbol;
            if (method is not null)
            {
                if (IsOffloadMethod(method, out var offloadLabel))
                    return new LambdaContext(LambdaRole.Offload, CallbackKind.None, offloadLabel);

                if (TryGetCallbackKind(method, out var kind, out var label))
                    return new LambdaContext(LambdaRole.Callback, kind, label);
            }
        }

        if (TryGetCreationForLambda(lambda, out var creation) && creation is not null)
        {
            var created = model.GetTypeInfo(creation).Type;
            var fullName = created?.ToDisplayString() ?? string.Empty;
            if (fullName == "System.Threading.Thread")
                return new LambdaContext(LambdaRole.Offload, CallbackKind.None, "new Thread");
            if (fullName == "System.Threading.Timer" || fullName == "System.Timers.Timer")
                return new LambdaContext(LambdaRole.Offload, CallbackKind.None, "new Timer");
        }

        return new LambdaContext(LambdaRole.Unknown, CallbackKind.None, string.Empty);
    }

    /// <summary>
    /// Walks outward from a syntax node to the nearest callback or offload boundary. A
    /// nested explicit offload inside a handler wins (the call is background work); a
    /// callback registration inside an offload wins in the other direction.
    /// </summary>
    public static bool TryGetCallbackContext(SyntaxNode node, SemanticModel model, out CallbackKind kind, out string label)
    {
        kind = CallbackKind.None;
        label = string.Empty;

        foreach (var ancestor in node.Ancestors())
        {
            if (ancestor is AnonymousFunctionExpressionSyntax lambda)
            {
                var context = ClassifyLambda(lambda, model);
                if (context.Role == LambdaRole.Offload) return false;
                if (context.Role == LambdaRole.Callback)
                {
                    kind = context.Kind;
                    label = context.Label;
                    return true;
                }

                continue;
            }

            if (ancestor is LocalFunctionStatementSyntax) return false;

            if (ancestor is MethodDeclarationSyntax method)
            {
                if (IsLifecycleMethod(method, model, out var methodName))
                {
                    kind = CallbackKind.Lifecycle;
                    label = methodName;
                    return true;
                }

                return false;
            }
        }

        return false;
    }

    /// <summary>
    /// Returns true when the node sits inside an explicit offload lambda such as Task.Run.
    /// A callback registration nested inside that offload (TryPostToOwner and friends)
    /// stops the search because that work returns to the owner thread.
    /// </summary>
    public static bool IsInOffloadContext(SyntaxNode node, SemanticModel model, out string offloadLabel)
    {
        offloadLabel = string.Empty;

        foreach (var ancestor in node.Ancestors())
        {
            if (ancestor is AnonymousFunctionExpressionSyntax lambda)
            {
                var context = ClassifyLambda(lambda, model);
                if (context.Role == LambdaRole.Offload)
                {
                    offloadLabel = context.Label;
                    return true;
                }

                if (context.Role == LambdaRole.Callback) return false;
                continue;
            }

            if (ancestor is LocalFunctionStatementSyntax) return false;
            if (ancestor is MethodDeclarationSyntax) return false;
        }

        return false;
    }

    public static bool IsEventSubscriptionInvocation(InvocationExpressionSyntax invocation, SemanticModel model, out string label)
    {
        label = string.Empty;
        var method = model.GetSymbolInfo(invocation).Symbol as IMethodSymbol;
        if (method is null) return false;

        var containingType = method.ContainingType;
        var ns = containingType?.ContainingNamespace?.ToDisplayString() ?? string.Empty;
        if (!ns.StartsWith(EventsNamespace, StringComparison.Ordinal)) return false;

        var typeName = containingType?.Name ?? string.Empty;
        if (!typeName.EndsWith("Subscriptions", StringComparison.Ordinal)) return false;

        label = typeName + "." + method.Name;
        return true;
    }

    public static bool IsLoop(SyntaxNode node)
    {
        foreach (var ancestor in node.Ancestors())
        {
            if (ancestor is ForStatementSyntax ||
                ancestor is ForEachStatementSyntax ||
                ancestor is ForEachVariableStatementSyntax ||
                ancestor is WhileStatementSyntax ||
                ancestor is DoStatementSyntax)
            {
                return true;
            }

            if (ancestor is AnonymousFunctionExpressionSyntax ||
                ancestor is BaseMethodDeclarationSyntax)
            {
                // Do not count a loop that is outside the nearest function boundary.
                return false;
            }
        }

        return false;
    }

    public static bool IsLifecycleMethod(MethodDeclarationSyntax method, SemanticModel model, out string name)
    {
        name = string.Empty;
        var symbol = model.GetDeclaredSymbol(method);
        if (symbol is null || !DerivesFromPlugin(symbol.ContainingType)) return false;

        for (var i = 0; i < LifecycleMethodNames.Length; i++)
        {
            if (symbol.Name == LifecycleMethodNames[i])
            {
                name = symbol.Name;
                return true;
            }
        }

        return false;
    }

    /// <summary>Recognises a blocking wait invocation that is safe to report from syntax.</summary>
    public static bool TryGetBlockingInvocation(InvocationExpressionSyntax invocation, SemanticModel model, out string display)
    {
        display = string.Empty;
        var method = model.GetSymbolInfo(invocation).Symbol as IMethodSymbol;
        if (method is null) return false;

        var ns = method.ContainingNamespace?.ToDisplayString() ?? string.Empty;
        var typeName = method.ContainingType?.Name ?? string.Empty;

        if (method.Name == "Wait" || method.Name == "WaitOne")
        {
            if (ns == "System.Threading.Tasks" || ns == "System.Threading")
            {
                display = typeName + "." + method.Name;
                return true;
            }
        }

        if (method.Name == "WaitAll" || method.Name == "WaitAny")
        {
            if (ns == "System.Threading.Tasks")
            {
                display = typeName + "." + method.Name;
                return true;
            }
        }

        if (method.Name == "GetResult" && typeName.EndsWith("Awaiter", StringComparison.Ordinal))
        {
            display = "GetAwaiter().GetResult()";
            return true;
        }

        if (method.Name == "Sleep" && typeName == "Thread" && ns == "System.Threading")
        {
            display = "Thread.Sleep";
            return true;
        }

        if (method.Name == "SpinUntil" && typeName == "SpinWait" && ns == "System.Threading")
        {
            display = "SpinWait.SpinUntil";
            return true;
        }

        return false;
    }

    /// <summary>Recognises Task&lt;T&gt;.Result / ValueTask&lt;T&gt;.Result.</summary>
    public static bool TryGetBlockingResult(MemberAccessExpressionSyntax access, SemanticModel model, out string display)
    {
        display = string.Empty;
        if (access.Name.Identifier.Text != "Result") return false;

        var property = model.GetSymbolInfo(access).Symbol as IPropertySymbol;
        if (property is null) return false;

        var ns = property.ContainingType?.ContainingNamespace?.ToDisplayString() ?? string.Empty;
        var typeName = property.ContainingType?.Name ?? string.Empty;
        if (ns != "System.Threading.Tasks") return false;
        if (!typeName.StartsWith("Task", StringComparison.Ordinal) &&
            !typeName.StartsWith("ValueTask", StringComparison.Ordinal))
        {
            return false;
        }

        display = "Task.Result";
        return true;
    }

    public static bool IsRiskyEventHandlerOperation(IMethodSymbol method, out string display)
    {
        display = string.Empty;
        var typeName = method.ContainingType?.Name ?? string.Empty;
        var ns = method.ContainingNamespace?.ToDisplayString() ?? string.Empty;
        var name = method.Name;

        if (typeName == "Process" && ns == "System.Diagnostics" && name == "Start")
        {
            display = "Process.Start";
            return true;
        }

        if (typeName == "Environment" && ns == "System" && (name == "Exit" || name == "FailFast"))
        {
            display = "Environment." + name;
            return true;
        }

        var isFileMutation = typeName == "File" && ns == "System.IO" &&
            (name == "Delete" || name == "WriteAllText" || name == "WriteAllBytes" ||
             name == "WriteAllLines" || name == "AppendAllText" || name == "AppendAllLines" ||
             name == "Move" || name == "Copy" || name == "Replace" || name == "Create" ||
             name == "CreateText" || name == "AppendText" || name == "OpenWrite" || name == "Open");
        if (isFileMutation)
        {
            display = "File." + name;
            return true;
        }

        var isDirectoryMutation = typeName == "Directory" && ns == "System.IO" &&
            (name == "Delete" || name == "CreateDirectory" || name == "Move");
        if (isDirectoryMutation)
        {
            display = "Directory." + name;
            return true;
        }

        return false;
    }

    /// <summary>Matches the SDK callback registration APIs listed in README "Callback surfaces".</summary>
    private static bool TryGetCallbackKind(IMethodSymbol method, out CallbackKind kind, out string label)
    {
        kind = CallbackKind.None;
        label = string.Empty;

        var containingType = method.ContainingType;
        var typeName = containingType?.Name ?? string.Empty;
        var ns = containingType?.ContainingNamespace?.ToDisplayString() ?? string.Empty;

        if (ns.StartsWith(EventsNamespace, StringComparison.Ordinal) &&
            typeName.EndsWith("Subscriptions", StringComparison.Ordinal))
        {
            kind = CallbackKind.EventHandler;
            label = "Events." + typeName.Replace("Subscriptions", string.Empty) + "." + method.Name;
            return true;
        }

        if (typeName == "Plugin" && ns == PluginNamespace && method.Name == "OnItemUsed")
        {
            kind = CallbackKind.EventHandler;
            label = "OnItemUsed";
            return true;
        }

        if (typeName == "Plugin" && ns == PluginNamespace &&
            (method.Name == "RunOnServerAsync" || method.Name == "RunOnce" ||
             method.Name == "RunEvery" || method.Name == "OnServerReady" ||
             method.Name == "TryPostToOwner"))
        {
            kind = CallbackKind.OwnerWork;
            label = method.Name;
            return true;
        }

        if ((typeName == "IPluginCommands" || typeName == "PluginCommandRegistry" ||
             typeName == "AdminCommandExtensions") &&
            method.Name.StartsWith("Register", StringComparison.Ordinal))
        {
            kind = CallbackKind.CommandHandler;
            label = "Commands." + method.Name;
            return true;
        }

        if (typeName == "DamagePatches" &&
            (method.Name == "Prefix" || method.Name == "Replace" || method.Name == "Postfix"))
        {
            kind = CallbackKind.PatchHandler;
            label = "Patches.Damage." + method.Name;
            return true;
        }

        return false;
    }

    private static bool IsOffloadMethod(IMethodSymbol method, out string label)
    {
        label = string.Empty;
        var typeName = method.ContainingType?.Name ?? string.Empty;
        var ns = method.ContainingNamespace?.ToDisplayString() ?? string.Empty;
        if (ns == "System.Threading.Tasks")
        {
            if (typeName == "Task" && method.Name == "Run") { label = "Task.Run"; return true; }
            if (typeName == "Task" && method.Name == "ContinueWith") { label = "Task.ContinueWith"; return true; }
            if (typeName == "TaskFactory" && method.Name == "StartNew") { label = "Task.Factory.StartNew"; return true; }
            if (typeName == "Parallel" &&
                (method.Name == "ForEach" || method.Name == "For" || method.Name == "Invoke"))
            {
                label = "Parallel." + method.Name;
                return true;
            }
        }

        if (ns == "System.Threading")
        {
            if (typeName == "ThreadPool" &&
                (method.Name == "QueueUserWorkItem" || method.Name == "UnsafeQueueUserWorkItem"))
            {
                label = "ThreadPool.QueueUserWorkItem";
                return true;
            }
        }

        return false;
    }

    private static bool TryGetInvocationForLambda(AnonymousFunctionExpressionSyntax lambda, out InvocationExpressionSyntax? invocation)
    {
        invocation = null;
        var parent = lambda.Parent;
        while (parent is ParenthesizedExpressionSyntax || parent is CastExpressionSyntax)
            parent = parent.Parent;

        if (parent is ArgumentSyntax argument && argument.Parent is ArgumentListSyntax list)
        {
            if (list.Parent is InvocationExpressionSyntax found)
            {
                invocation = found;
                return true;
            }
        }

        return false;
    }

    private static bool TryGetCreationForLambda(AnonymousFunctionExpressionSyntax lambda, out ObjectCreationExpressionSyntax? creation)
    {
        creation = null;
        var parent = lambda.Parent;
        while (parent is ParenthesizedExpressionSyntax || parent is CastExpressionSyntax)
            parent = parent.Parent;

        if (parent is ArgumentSyntax argument && argument.Parent is ArgumentListSyntax list &&
            list.Parent is ObjectCreationExpressionSyntax found)
        {
            creation = found;
            return true;
        }

        return false;
    }
}
