using System.Collections.Immutable;
using Microsoft.CodeAnalysis;

namespace SLForge.Analyzers;

/// <summary>
/// Single source of truth for SLFDEV descriptors. Every descriptor carries a stable id,
/// title, severity, category, help link and an explicit PROVEN or HEURISTIC tag.
/// </summary>
public static class SlfDevRules
{
    /// <summary>
    /// The pattern the diagnostic reports is established by syntax and/or the semantic
    /// model (for example: a blocking API is invoked inside a callback whose registration
    /// is visible in the same compilation unit). This is not a runtime-failure claim.
    /// </summary>
    public const string Proven = "PROVEN";

    /// <summary>
    /// The pattern is only a risk indicator: the analyzer makes an assumption about
    /// execution context or intent that the compilation cannot prove.
    /// </summary>
    public const string Heuristic = "HEURISTIC";

    public const string CategoryReliability = "Reliability";
    public const string CategoryThreading = "Threading";
    public const string CategoryLifetime = "Lifetime";
    public const string CategoryCompatibility = "Compatibility";
    public const string CategorySafety = "Safety";

    public static readonly DiagnosticDescriptor BlockingInGameCallback = Create(
        DiagnosticIds.BlockingInGameCallback,
        title: "Blocking operation inside a game callback",
        messageFormat: "Blocking call '{0}' runs inside SLForge callback '{1}' and can stall the host owner thread",
        category: CategoryReliability,
        severity: DiagnosticSeverity.Warning,
        classification: Proven,
        description:
            "Detects Task.Wait, Task<T>.Result, GetAwaiter().GetResult(), Thread.Sleep and similar " +
            "blocking waits inside an SLForge event handler, plugin lifecycle method, owner-work " +
            "callback, command handler or damage-patch handler. Such callbacks run on the owner " +
            "thread, so blocking can stall the game or deadlock against the owner queue.");

    public static readonly DiagnosticDescriptor OwnerThreadAccess = Create(
        DiagnosticIds.OwnerThreadAccess,
        title: "Live SDK state access from a worker context",
        messageFormat: "Live SDK member '{0}' is accessed inside '{1}'; live SDK access requires the owner-command context",
        category: CategoryThreading,
        severity: DiagnosticSeverity.Warning,
        classification: Heuristic,
        description:
            "Flags access to SLForge.SDK.Features/World members inside an explicit offload context " +
            "(Task.Run, Task.ContinueWith, ThreadPool.QueueUserWorkItem, new Thread, Timer or " +
            "Parallel.ForEach). The analyzer cannot see arbitrary thread context, methods called " +
            "by reference, or awaits inside async handlers, so this rule is best-effort.");

    public static readonly DiagnosticDescriptor StaleHandleStorage = Create(
        DiagnosticIds.StaleHandleStorage,
        title: "Handle-backed SDK value stored in static state",
        messageFormat: "Static member '{0}' stores handle-backed SDK value '{1}'; handles can expire on disconnect or world reset, so re-resolve with TryGet/Exists before use",
        category: CategoryLifetime,
        severity: DiagnosticSeverity.Warning,
        classification: Proven,
        description:
            "An EntityHandle or a handle-backed SDK facade such as Player stored in a static field " +
            "or property can outlive the generation it was captured from. This rule reports only " +
            "static storage; it does not prove the stored handle is already stale.");

    public static readonly DiagnosticDescriptor SubscriptionLifetime = Create(
        DiagnosticIds.SubscriptionLifetime,
        title: "Event subscription registered repeatedly or inside a handler",
        messageFormat: "Subscription '{0}' is created {1}; each call adds another handler for the current plugin generation",
        category: CategoryLifetime,
        severity: DiagnosticSeverity.Warning,
        classification: Proven,
        description:
            "Flags an SLForge event subscription call inside a loop or inside an event handler. " +
            "Subscriptions are owned by the plugin generation, but repeated registration in the " +
            "same generation accumulates duplicate callbacks. Discarding the returned IDisposable " +
            "alone is not reported: the SDK removes generation subscriptions on unload.");

    public static readonly DiagnosticDescriptor UnsupportedSdkCapability = Create(
        DiagnosticIds.UnsupportedSdkCapability,
        title: "Unsupported or proposed SDK capability referenced",
        messageFormat: "'{0}' is not a current SLForge SDK capability (for example, custom roles are PROPOSED only); use supported SDK APIs",
        category: CategoryCompatibility,
        severity: DiagnosticSeverity.Warning,
        classification: Heuristic,
        description:
            "Flags identifiers that name present-day gaps in the managed SDK, currently the " +
            "PROPOSED custom-roles extension point. The rule is name-based and only reports " +
            "unresolved references reachable from a plugin class or an SLForge using directive; " +
            "a user type that happens to share a name is ignored when it resolves.");

    public static readonly DiagnosticDescriptor RiskyOperationInEventHandler = Create(
        DiagnosticIds.RiskyOperationInEventHandler,
        title: "Risky side-effecting operation inside an event handler",
        messageFormat: "'{0}' runs inside an event handler; blocking file, process or process-exit work on the owner thread can stall the game",
        category: CategorySafety,
        severity: DiagnosticSeverity.Warning,
        classification: Proven,
        description:
            "Flags Process.Start, Environment.Exit/FailFast, File/Directory mutation and similar " +
            "synchronous side effects inside an SLForge event subscription handler. The occurrence " +
            "is proven; whether the operation actually stalls the game depends on the operation " +
            "and the environment.");

    public static readonly DiagnosticDescriptor AsyncVoidCallback = Create(
        DiagnosticIds.AsyncVoidCallback,
        title: "Async void callback used as a game handler",
        messageFormat: "Async lambda is converted to a void-returning handler for '{0}'; continuations after await leave the owner thread and exceptions are unobservable",
        category: CategoryReliability,
        severity: DiagnosticSeverity.Warning,
        classification: Proven,
        description:
            "An async lambda passed where an Action/Action<T> callback is expected becomes async " +
            "void. After the first incomplete await the continuation is no longer in the owner " +
            "callback, and an exception cannot be observed by the host. Use RunOnServerAsync or " +
            "explicit owner posts instead.");

    public static readonly ImmutableArray<DiagnosticDescriptor> All = ImmutableArray.Create(
        BlockingInGameCallback,
        OwnerThreadAccess,
        StaleHandleStorage,
        SubscriptionLifetime,
        UnsupportedSdkCapability,
        RiskyOperationInEventHandler,
        AsyncVoidCallback);

    private static DiagnosticDescriptor Create(
        string id,
        string title,
        string messageFormat,
        string category,
        DiagnosticSeverity severity,
        string classification,
        string description)
    {
        return new DiagnosticDescriptor(
            id,
            title,
            messageFormat,
            category,
            severity,
            isEnabledByDefault: true,
            description: description,
            helpLinkUri: DiagnosticIds.HelpLink(id),
            customTags: new[] { classification });
    }
}
