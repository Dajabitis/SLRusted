using System.Runtime.CompilerServices;
using System.Runtime.Loader;
using SLForge.Host.Loader;

namespace SLForge.Greenfield.Tests;

internal static class Program
{
    private static void Main()
    {
        DeclaredIdentityIsCheckedBeforeOpening();
        ResolutionFailureReleasesTheOpenedContext();
        UnconfirmedRetirementNeverEnablesTheReplacement();
        CollectibleContextIsReleasedOnlyWithoutOutsideReferences();
    }

    private static void DeclaredIdentityIsCheckedBeforeOpening()
    {
        var loader = new PluginManager<object>((_, _) => throw new Exception("Unexpected bind."));
        var source = new PluginImageSource(() => throw new Exception("Unexpected ALC creation."),
            _ => throw new Exception("Unexpected resolution.")) { DeclaredId = "fixture.real" };
        try { loader.Load("fixture.alias", source); throw new Exception("Aliased package was admitted."); }
        catch (InvalidDataException failure) when (failure.Message.Contains("fixture.real", StringComparison.Ordinal)) { }
        using var active = loader.EnterCallbacks();
        Require(active.Count == 0, "A package cannot enroll under a caller-supplied alias.");
    }

    private static void ResolutionFailureReleasesTheOpenedContext()
    {
        int unloadRequests = 0;
        int bindCalls = 0;
        var source = new PluginImageSource(
            () => NewContext("unresolved", () => unloadRequests++),
            _ => throw new TypeLoadException("expected-resolution-failure"));
        var loader = new PluginManager<object>((_, _) => { bindCalls++; return new ProbeSession(); });

        try { loader.Load("first", source); throw new Exception("Missing resolution failure."); }
        catch (TypeLoadException failure) when (failure.Message == "expected-resolution-failure") { }
        Require(unloadRequests == 1 && bindCalls == 0, "Failed ResolveEntry must release exactly its own context before Bind.");
        using var active = loader.EnterCallbacks();
        Require(active.Count == 0, "A failed resolution must not admit a generation.");
    }

    private static void UnconfirmedRetirementNeverEnablesTheReplacement()
    {
        int oldUnloads = 0, replacementUnloads = 0, binds = 0;
        PluginGeneration? oldOwner = null;
        var oldSession = new ProbeSession();
        var loader = new PluginManager<object>((owner, _) =>
        {
            binds++;
            oldOwner ??= owner;
            return oldSession;
        });
        var old = new PluginImageSource(() => NewContext("old", () => oldUnloads++), ResolveProbe);
        var replacement = new PluginImageSource(() => NewContext("next", () => replacementUnloads++), ResolveProbe);
        loader.Load("same-id", old);
        try { loader.Reload("same-id", replacement); throw new Exception("Missing pending-retirement failure."); }
        catch (InvalidOperationException failure) when (failure.Message.Contains("earlier generation", StringComparison.Ordinal)) { }

        Require(binds == 1 && oldSession.Enables == 1 && oldSession.Retires == 1,
            "The prepared replacement must not bind, enable, retire, or receive plugin shutdown callbacks.");
        Require(oldUnloads == 0 && replacementUnloads == 1, "Only the never-enabled replacement context may unload.");
        using (var view = loader.EnterCallbacks()) Require(view.Count == 0, "Retiring instances must not receive new callbacks.");
        try { loader.Load("same-id", old); throw new Exception("Missing duplicate-generation guard."); }
        catch (InvalidOperationException failure) when (failure.Message.Contains("retiring plugin ID", StringComparison.Ordinal)) { }

        oldSession.IsRetired = true;
        loader.CompleteRetirement(oldOwner!);
        Require(oldUnloads == 1 && replacementUnloads == 1 && oldSession.Retires == 1,
            "Acknowledging the original owner must release that context, without repeating retirement.");
    }

    private static void CollectibleContextIsReleasedOnlyWithoutOutsideReferences()
    {
        WeakReference unreferenced = LoadAndUnload(holdEntry: false, out _);
        Require(CollectUntilReleased(unreferenced), "Unloaded context remained rooted after the loading frame returned.");

        WeakReference formerlyHeld = ObserveIntentionallyHeldContext();
        Require(CollectUntilReleased(formerlyHeld), "Context survived after the deliberate external reference went away.");
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static WeakReference ObserveIntentionallyHeldContext()
    {
        WeakReference context = LoadAndUnload(holdEntry: true, out Type? entry);
        GC.Collect();
        GC.WaitForPendingFinalizers();
        GC.Collect();
        Require(context.IsAlive && entry is not null, "A still-held collectible type must keep its context alive.");
        GC.KeepAlive(entry);
        return context;
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static WeakReference LoadAndUnload(bool holdEntry, out Type? held)
    {
        WeakReference? observed = null;
        Type? kept = null;
        var source = new PluginImageSource(
            () =>
            {
                var context = new AssemblyLoadContext("weak-control", isCollectible: true);
                observed = new WeakReference(context);
                return context;
            },
            context =>
            {
                Type type = ResolveProbe(context);
                if (holdEntry) kept = type;
                return type;
            });
        var loader = new PluginManager<object>((_, _) => new ProbeSession { IsRetired = true });
        loader.Load("probe", source);
        loader.Unload("probe");
        held = kept;
        return observed ?? throw new InvalidOperationException("No context was created.");
    }

    private static bool CollectUntilReleased(WeakReference context)
    {
        for (int attempt = 0; attempt < 12 && context.IsAlive; attempt++)
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
            GC.Collect();
        }
        return !context.IsAlive;
    }

    private static AssemblyLoadContext NewContext(string name, Action unloading)
    {
        var context = new AssemblyLoadContext(name, isCollectible: true);
        context.Unloading += _ => unloading();
        return context;
    }

    private static Type ResolveProbe(AssemblyLoadContext context) =>
        context.LoadFromAssemblyPath(typeof(Program).Assembly.Location).GetType(typeof(Program).FullName!, throwOnError: true)!;

    private static void Require(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException(message);
    }

    private sealed class ProbeSession : IPluginSession<object>
    {
        internal int Enables { get; private set; }
        internal int Retires { get; private set; }
        public bool IsRetired { get; set; }
        public object Enable() { Enables++; return this; }
        public void Retire() { Retires++; }
    }
}
