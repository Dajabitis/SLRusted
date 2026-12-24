using System.Runtime.CompilerServices;
using System.Runtime.Loader;
using SLForge.Host.Loader;

namespace SLForge.Greenfield.Tests;

internal static class Program
{
    private static void Main(string[] args)
    {
        if (args is ["--dependency-graph"]) { DependencyEdgesProtectProviders(); return; }
        if (args is ["--stop-acknowledgement-failure"]) { FailedAcknowledgementDoesNotBlockIndependentStops(); return; }
        if (args is ["--retirement-cleanup-retry"]) { CleanupRetryKeepsDependenciesUntilAcknowledged(); return; }
        if (args is ["--retirement-faults"]) { RetirementAndProbeErrorsAreBothRetained(); return; }
        if (args is ["--qualification-boundary"]) { ReloadSeparatesQualificationFromRetirement(); return; }
        if (args is ["--context-custody"]) { AContextCannotBeClaimedTwice(); return; }
        if (args is ["--retired-instance-lease"]) { PendingRetirementDropsOnlyThePublishedInstanceLease(); return; }
        if (args is ["--context-custody-cross-manager"]) { LoaderHardeningContracts.ProcessWideContextCustody(); return; }
        if (args is ["--invalid-context"]) { LoaderHardeningContracts.InvalidContextRejectedBeforeClaim(); return; }
        if (args is ["--owner-thread"]) { LoaderHardeningContracts.OwnerThreadEnforcement(); return; }
        if (args is ["--sealed-discovery"]) { LoaderHardeningContracts.SealedRosterRejectsDiscoveredBeforeOpen(); return; }
        if (args is ["--reentrant-discovery"]) { LoaderHardeningContracts.ReentrantDiscoveryKeepsQualificationPrecedence(); return; }
        if (args is ["--rollback-source-failure"]) { LoaderHardeningContracts.RollbackSourceFailureIsReported(); return; }
        if (args is ["--acknowledged-retirement-fault"]) { LoaderHardeningContracts.PreviousRetirementFaultAfterAcknowledgementRestoresFreshGeneration(); return; }
        if (args is ["--installation-scope"]) { PackagesContracts.InstallationScopeMissingFieldsAreRejected(); return; }
        if (args is ["--manifest-v1-refusal"]) { PackagesContracts.ApiVersionOneIsRefusedWithClearDiagnostic(); return; }
        if (args is ["--standalone-v2-layout"]) { PackagesContracts.StandaloneV2LayoutHasSeparateDiagnostic(); return; }
        if (args is ["--manifest-duplicate-fields"]) { PackagesContracts.SidecarManifestRejectsDuplicateFields(); return; }
        if (args is ["--zip-package"]) { PackagesContracts.ArchivesAreReadLikeDirectories(); return; }
        if (args is ["--reload-provenance", ..]) { ReloadProvenanceContracts.Run(args.AsSpan(1)); return; }
        if (args.Length != 0) throw new ArgumentException("Unknown loader contract selector.");
        DependencyEdgesProtectProviders();
        DeclaredIdentityIsCheckedBeforeOpening();
        ResolutionFailureReleasesTheOpenedContext();
        UnconfirmedRetirementNeverEnablesTheReplacement();
        FailedAcknowledgementDoesNotBlockIndependentStops();
        CleanupRetryKeepsDependenciesUntilAcknowledged();
        RetirementAndProbeErrorsAreBothRetained();
        ReloadSeparatesQualificationFromRetirement();
        AContextCannotBeClaimedTwice();
        CollectibleContextIsReleasedOnlyWithoutOutsideReferences();
        PendingRetirementDropsOnlyThePublishedInstanceLease();
        LoaderHardeningContracts.ProcessWideContextCustody();
        LoaderHardeningContracts.InvalidContextRejectedBeforeClaim();
        LoaderHardeningContracts.OwnerThreadEnforcement();
        LoaderHardeningContracts.SealedRosterRejectsDiscoveredBeforeOpen();
        LoaderHardeningContracts.ReentrantDiscoveryKeepsQualificationPrecedence();
        LoaderHardeningContracts.RollbackSourceFailureIsReported();
        LoaderHardeningContracts.PreviousRetirementFaultAfterAcknowledgementRestoresFreshGeneration();
        PackagesContracts.InstallationScopeMissingFieldsAreRejected();
        PackagesContracts.ApiVersionOneIsRefusedWithClearDiagnostic();
        PackagesContracts.StandaloneV2LayoutHasSeparateDiagnostic();
        PackagesContracts.SidecarManifestRejectsDuplicateFields();
        PackagesContracts.ArchivesAreReadLikeDirectories();
    }

    private static void DependencyEdgesProtectProviders()
    {
        var sessions = new Dictionary<string, ProbeSession>(StringComparer.Ordinal);
        PluginGeneration? childOwner = null;
        var loader = new PluginManager<object>((owner, _) =>
        {
            var session = new ProbeSession { IsRetired = owner.Id != "child" };
            sessions[owner.Id] = session;
            if (owner.Id == "child") childOwner = owner;
            return session;
        });
        int contexts = 0;
        var baseImage = new PluginImageSource(
            () => { contexts++; return NewContext("dependency", () => { }); }, ResolveProbe);
        var child = baseImage with { RequiredIds = ["base"] };
        Reject(() => loader.Load("child", child), "requires live");
        Reject(() => loader.Load("self", baseImage with { RequiredIds = ["self"] }), "requires live");
        try { loader.Load("duplicate", baseImage with { RequiredIds = ["base", "base"] }); throw new Exception("Duplicate edge accepted."); }
        catch (InvalidDataException) { }
        Require(contexts == 0, "Invalid dependency metadata opened an ALC.");
        loader.Load("base", baseImage);
        loader.Load("child", child);
        loader.Load("neighbor", baseImage);
        loader.Load("independent", baseImage);
        Reject(() => loader.Unload("base"), "still requires");
        Reject(() => loader.Reload("base", baseImage), "still requires");
        Reject(() => loader.Reload("child", baseImage), "Dependency changes");
        Require(contexts == 4 && sessions["neighbor"].Retires == 0, "Rejected transitions affected a healthy plugin.");
        Reject(() => loader.Unload("child"), "was not released");
        Reject(() => loader.Unload("base"), "still requires");
        loader.Unload("independent");
        sessions["child"].IsRetired = true;
        PluginGeneration? foreignOwner = null;
        var other = new PluginManager<object>((owner, _) =>
        {
            foreignOwner = owner;
            return new ProbeSession { IsRetired = true };
        });
        other.Load("base", baseImage);
        other.Load("child", child);
        Require(foreignOwner!.Number == childOwner!.Number, "Negative control requires the same generation number.");
        Reject(() => loader.CompleteRetirement(foreignOwner), "not ready");
        other.Unload("child");
        other.Unload("base");
        loader.CompleteRetirement(childOwner);
        loader.Load("child", child);
        var previousOwner = childOwner;
        sessions["child"].IsRetired = true;
        loader.Reload("child", child);
        Require(!ReferenceEquals(previousOwner, childOwner), "Unchanged-edge leaf reload did not publish a fresh owner.");
        sessions["child"].IsRetired = true;
        loader.Unload("child");
        loader.Unload("base");
        using (var view = loader.EnterCallbacks())
            Require(view.Count == 1 && view[0].Owner.Id == "neighbor", "Old edges or unrelated generations changed.");
        loader.Unload("neighbor");
        Console.WriteLine("PASS: dependency edges protect providers across active, pending and reload transitions");

        static void Reject(Action action, string reason)
        {
            try { action(); throw new Exception($"Missing refusal: {reason}."); }
            catch (InvalidOperationException failure) when (failure.Message.Contains(reason, StringComparison.Ordinal)) { }
        }
    }

    private static void FailedAcknowledgementDoesNotBlockIndependentStops()
    {
        var provider = new ProbeSession { IsRetired = true };
        var independent = new ProbeSession { IsRetired = true };
        var consumer = new ProbeSession();
        var loader = new PluginManager<object>((owner, _) => owner.Id switch
        {
            "provider" => provider,
            "independent" => independent,
            "consumer" => consumer,
            _ => throw new InvalidOperationException("Unexpected plugin."),
        });
        var contextsReleased = new List<string>();
        PluginImageSource Source(string id) =>
            new(() => NewContext(id, () => contextsReleased.Add(id)), ResolveProbe);
        loader.Load("provider", Source("provider"));
        loader.Load("consumer", Source("consumer") with { RequiredIds = ["provider"] });
        loader.Load("independent", Source("independent"));
        try { loader.Unload("consumer"); throw new InvalidOperationException("Missing refusal."); }
        catch (InvalidOperationException failure) when (failure.Message.Contains("was not released", StringComparison.Ordinal)) { }

        var probeFailure = new InvalidDataException("expected retirement acknowledgement probe failure");
        consumer.RetirementProbeFailure = probeFailure;
        try { loader.StopAll(); throw new InvalidOperationException("Missing stop failure."); }
        catch (AggregateException failure)
        {
            Require(failure.InnerExceptions.Any(error => ReferenceEquals(error, probeFailure)) &&
                failure.InnerExceptions.Any(error => error.Message.Contains("still requires 'provider'", StringComparison.Ordinal)),
                "Stop should report the failed probe and the still-blocked provider.");
        }

        Require(independent.Retires == 1 && provider.Retires == 0 && consumer.Retires == 1 &&
            contextsReleased.SequenceEqual(["independent"]) && loader.HasPendingRetirements,
            "Refused acknowledgement must preserve the consumer and provider, but stop the independent plugin.");
        using (var view = loader.EnterCallbacks())
            Require(view.Count == 1 && view[0].Owner.Id == "provider", "Unexpected owner remained visible after partial stop.");

        consumer.RetirementProbeFailure = null;
        consumer.IsRetired = true;
        loader.StopAll();
        Require(provider.Retires == 1 && consumer.Retires == 1 && independent.Retires == 1 &&
            contextsReleased.SequenceEqual(["independent", "consumer", "provider"]) && !loader.HasPendingRetirements,
            "Retry should release the acknowledged consumer before its provider without repeating retirement.");
        using (var view = loader.EnterCallbacks())
            Require(view.Count == 0, "Retry did not finish shutting down the roster.");
        Console.WriteLine("PASS: failed retirement acknowledgement is isolated; retry releases dependent before provider");
    }

    private static void CleanupRetryKeepsDependenciesUntilAcknowledged()
    {
        var consumer = new RetryingSession();
        var provider = new ProbeSession { IsRetired = true };
        var released = new List<string>();
        var loader = new PluginManager<object>((owner, _) => owner.Id == "consumer" ? consumer : provider);
        PluginImageSource Source(string id) =>
            new(() => NewContext(id, () => released.Add(id)), ResolveProbe);
        loader.Load("provider", Source("provider"));
        loader.Load("consumer", Source("consumer") with { RequiredIds = ["provider"] });

        try { loader.StopAll(); throw new InvalidDataException("Incomplete cleanup was accepted."); }
        catch (AggregateException) { }
        Require(consumer.Shutdowns == 1 && consumer.Retries == 0 && provider.Retires == 0 &&
            released.Count == 0 && loader.HasPendingRetirements, "The first failed cleanup released a context or retried inline.");

        try { loader.StopAll(); throw new InvalidDataException("Failed retry was accepted."); }
        catch (AggregateException failure)
        {
            Require(failure.InnerExceptions.Any(error => error.Message == "cleanup still blocked"),
                "Stop lost the cleanup failure.");
        }
        Require(consumer.Shutdowns == 1 && consumer.Retries == 1 && provider.Retires == 0 &&
            released.Count == 0 && loader.HasPendingRetirements, "A stop retry repeated shutdown or released an unacknowledged context.");

        consumer.AllowCleanup = true;
        Require(loader.RetryPluginRetirement("consumer"), "The operator could not finish pending cleanup.");
        Require(!loader.RetryPluginRetirement("consumer") && provider.Retires == 0,
            "The operator retried an already released generation or retired its provider.");
        loader.StopAll();
        Require(consumer.Shutdowns == 1 && consumer.Retries == 2 && provider.Retires == 1 &&
            released.SequenceEqual(["consumer", "provider"]) && !loader.HasPendingRetirements,
            "Acknowledged cleanup did not release the consumer before its provider.");
        Console.WriteLine("PASS: one cleanup retry per stop; shutdown runs once and dependency release waits for acknowledgement");
    }

    private sealed class RetryingSession : IPluginSession<object>
    {
        public int Shutdowns { get; private set; }
        public int Retries { get; private set; }
        public bool AllowCleanup { get; set; }
        public bool IsRetired { get; private set; }

        public object Enable() => new();

        public void Retire()
        {
            Shutdowns++;
            throw new InvalidOperationException("initial cleanup blocked");
        }

        public void RetryRetirement()
        {
            Retries++;
            if (!AllowCleanup) throw new InvalidOperationException("cleanup still blocked");
            IsRetired = true;
        }
    }

    private static void RetirementAndProbeErrorsAreBothRetained()
    {
        foreach (var (retireFails, probeFails) in new[] { (true, true), (true, false), (false, true) })
        {
            var retireFailure = new InvalidDataException("retirement callback failed");
            var probeFailure = new InvalidOperationException("acknowledgement probe failed");
            var provider = new ProbeSession { IsRetired = true };
            var consumer = new ProbeSession
            {
                RetirementFailure = retireFails ? retireFailure : null,
                RetirementProbeFailure = probeFails ? probeFailure : null,
            };
            var released = new List<string>();
            var loader = new PluginManager<object>((owner, _) => owner.Id == "provider" ? provider : consumer);
            PluginImageSource Source(string id) =>
                new(() => NewContext(id, () => released.Add(id)), ResolveProbe);
            loader.Load("provider", Source("provider"));
            var child = Source("consumer") with { RequiredIds = ["provider"] };
            loader.Load("consumer", child);

            var error = Observe(() => loader.Unload("consumer"));
            if (retireFails && probeFails)
                Require(error is AggregateException both && both.InnerExceptions.Count == 2 &&
                    ReferenceEquals(both.InnerExceptions[0], retireFailure) && ReferenceEquals(both.InnerExceptions[1], probeFailure),
                    "The retirement and acknowledgement errors must both be retained in order.");
            else if (retireFails)
                Require(error is InvalidOperationException && error.Message.Contains("was not released", StringComparison.Ordinal) &&
                    ReferenceEquals(error.InnerException, retireFailure), "A sole retirement error lost its previous status or cause.");
            else
                Require(ReferenceEquals(error, probeFailure), "A sole acknowledgement error must be preserved unchanged.");

            Require(loader.HasPendingRetirements && released.Count == 0 && consumer.Retires == 1 && provider.Retires == 0,
                "Failed retirement must retain the context and its dependency edge.");
            Require(Observe(() => loader.Load("consumer", child)).Message.Contains("retiring plugin ID", StringComparison.Ordinal) &&
                Observe(() => loader.Unload("provider")).Message.Contains("still requires 'provider'", StringComparison.Ordinal),
                "A pending generation must block same-ID load and retirement of its provider.");
            using (var view = loader.EnterCallbacks())
                Require(view.Count == 1 && view[0].Owner.Id == "provider", "Pending consumer was admitted to callbacks.");

            consumer.RetirementProbeFailure = null;
            consumer.IsRetired = true;
            loader.StopAll();
            Require(released.SequenceEqual(["consumer", "provider"]) && consumer.Retires == 1 && provider.Retires == 1 &&
                !loader.HasPendingRetirements, "Acknowledgement retry must release the consumer once before its provider.");
        }

        Console.WriteLine("PASS: combined retirement faults retained by identity; sole errors and dependency protection unchanged");

        static Exception Observe(Action action)
        {
            try { action(); }
            catch (Exception failure) { return failure; }
            throw new InvalidOperationException("Missing expected retirement refusal.");
        }
    }

    private static void ReloadSeparatesQualificationFromRetirement()
    {
        foreach (bool failAtBind in new[] { true, false })
        {
            var trace = new List<string>();
            var failure = new InvalidDataException(failAtBind ? "fixture bind failure" : "fixture enable failure");
            int oldOpened = 0;
            PluginImageSource Image(string prefix) => new(
                () =>
                {
                    string name = prefix == "old" ? $"old{++oldOpened}" : prefix;
                    trace.Add($"{name}.open");
                    return NewContext(name, () => trace.Add($"{name}.release"));
                },
                context =>
                {
                    trace.Add($"{context.Name}.resolve");
                    return ResolveProbe(context);
                });
            var loader = new PluginManager<object>((_, entry) =>
            {
                string name = AssemblyLoadContext.GetLoadContext(entry.Assembly)!.Name!;
                trace.Add($"{name}.bind");
                if (name == "replacement" && failAtBind) throw failure;
                return new LifecycleProbe(name, trace, name == "replacement" ? failure : null);
            });

            loader.Load("stable", Image("old"));
            ActivePlugin<object> first;
            using (var view = loader.EnterCallbacks()) first = view[0];
            trace.Clear();

            try { loader.Reload("stable", Image("replacement")); throw new Exception("Reload unexpectedly succeeded."); }
            catch (InvalidOperationException rollback) when (ReferenceEquals(rollback.InnerException, failure))
            {
                Require(rollback.Message.Contains("fresh generation", StringComparison.Ordinal), "Rollback diagnostic changed.");
            }
            var expected = new List<string> { "replacement.open", "replacement.resolve", "old1.retire", "old1.release", "replacement.bind" };
            if (!failAtBind) expected.AddRange(["replacement.enable", "replacement.retire"]);
            expected.AddRange(["replacement.release", "old2.open", "old2.resolve", "old2.bind", "old2.enable"]);
            Require(trace.SequenceEqual(expected), $"Incorrect qualification/retirement order: {string.Join(", ", trace)}");
            using (var view = loader.EnterCallbacks())
                Require(view.Count == 1 && view[0].Owner.Id == "stable" && view[0].Owner.Number > first.Owner.Number &&
                    !ReferenceEquals(view[0].Instance, first.Instance), "Rollback re-used the old generation or its instance.");
            Require(!loader.HasPendingRetirements, "Released replacement became a pending generation.");
            loader.StopAll();
            Require(trace.TakeLast(2).SequenceEqual(["old2.retire", "old2.release"]), "Restored generation did not retire once.");
        }
        Console.WriteLine("PASS: qualified-only reload failure discards image; bound failure retires session before rollback");
    }

    private sealed class LifecycleProbe(string name, List<string> trace, Exception? enableFailure) : IPluginSession<object>
    {
        public bool IsRetired { get; private set; }

        public object Enable()
        {
            trace.Add($"{name}.enable");
            if (enableFailure is not null) throw enableFailure;
            return this;
        }

        public void Retire()
        {
            trace.Add($"{name}.retire");
            IsRetired = true;
        }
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

    private static void AContextCannotBeClaimedTwice()
    {
        int resolves = 0, binds = 0, unloads = 0;
        var session = new ProbeSession();
        var loader = new PluginManager<object>((owner, _) =>
        {
            binds++;
            return owner.Id == "first" ? session : new ProbeSession { IsRetired = true };
        });
        var context = NewContext("reused", () => unloads++);
        Type? cachedEntry = null;
        var image = new PluginImageSource(() => context, candidate =>
        {
            resolves++;
            return cachedEntry ??= ResolveProbe(candidate);
        });

        loader.Load("first", image);
        PluginGeneration owner;
        using (var active = loader.EnterCallbacks()) owner = active[0].Owner;
        RejectReuse();
        try { loader.Unload("first"); throw new InvalidDataException("Expected unacknowledged retirement."); }
        catch (InvalidOperationException failure) when (failure.Message.Contains("was not released", StringComparison.Ordinal)) { }
        RejectReuse();
        session.IsRetired = true;
        loader.CompleteRetirement(owner);
        RejectReuse();
        Require(resolves == 1 && binds == 1 && unloads == 1 && !loader.HasPendingRetirements,
            "A repeated context reached resolution, binding, or another unload.");

        WeakReference released = OpenAndRetireFreshContext(loader);
        Require(CollectUntilReleased(released), "The live loader's context claims retained an unloaded context.");
        GC.KeepAlive(loader);
        Console.WriteLine("PASS: active, pending and released contexts cannot be reused; a live loader does not retain weak claims");

        void RejectReuse()
        {
            try { loader.Load("second", image); throw new InvalidDataException("A repeated context was accepted."); }
            catch (InvalidOperationException failure) when (failure.Message == "Package must return a fresh collectible load context.") { }
        }
    }

    private static void PendingRetirementDropsOnlyThePublishedInstanceLease()
    {
        foreach (bool throwDuringRetire in new[] { false, true })
        {
            PendingLease probe = CreatePendingLease(throwDuringRetire);
            Require(probe.Session.Retires == 1 && probe.Loader.HasPendingRetirements && probe.Unloads.Value == 0,
                "Retire must be attempted once while the unacknowledged context stays pending.");
            Require(CollectUntilReleased(probe.Instance),
                "An unpublished entry stayed alive after its session released its own instance reference.");
            Require(probe.Context.IsAlive && probe.Unloads.Value == 0,
                "Dropping the published instance must not unload or release its context before acknowledgement.");
            using (var view = probe.Loader.EnterCallbacks())
                Require(view.Count == 1 && view[0].Owner.Id == "provider",
                    "Pending entry was not unpublished or removed an unrelated live provider.");
            try { probe.Loader.Unload("provider"); throw new InvalidDataException("A still-required provider was unloaded."); }
            catch (InvalidOperationException failure) when (failure.Message == "Plugin 'child' still requires 'provider'.") { }
            try { probe.Loader.CompleteRetirement(probe.Owner); throw new InvalidDataException("Early retirement acknowledgement was accepted."); }
            catch (InvalidOperationException failure) when (failure.Message == "Generation is not ready to release.") { }

            probe.Session.IsRetired = true;
            probe.Loader.CompleteRetirement(probe.Owner);
            Require(!probe.Loader.HasPendingRetirements && probe.Unloads.Value == 1 && probe.Session.Retires == 1,
                "Acknowledgement did not trigger exactly one unload without a second Retire.");
            probe.Loader.StopAll();
            Require(probe.Unloads.Value == 1, "Stopping the now-independent provider unloaded the consumer twice.");
            Require(CollectUntilReleased(probe.Context), "The acknowledged collectible context remained rooted.");
            GC.KeepAlive(probe.Loader);
            GC.KeepAlive(probe.Session);
        }
        Console.WriteLine("PASS: pending retirement drops only the published instance lease, keeps the context/provider, unloads once after acknowledgement");
    }

    private sealed record PendingLease(PluginManager<object> Loader, PluginGeneration Owner, LeaseDroppingSession Session,
        WeakReference Instance, WeakReference Context, UnloadCounter Unloads);
    private sealed class UnloadCounter { internal int Value; }
    private sealed class LeaseProbe { }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static PendingLease CreatePendingLease(bool throwDuringRetire)
    {
        LeaseDroppingSession? session = null;
        PluginGeneration? childOwner = null;
        WeakReference? context = null;
        var unloads = new UnloadCounter();
        var loader = new PluginManager<object>((owner, entryType) =>
        {
            if (owner.Id != "child") return new ProbeSession { IsRetired = true };
            childOwner = owner;
            return session = new LeaseDroppingSession(entryType, throwDuringRetire);
        });
        var provider = new PluginImageSource(
            () => NewContext("lease-provider", static () => { }), ResolveProbe);
        var child = new PluginImageSource(
            () =>
            {
                var created = NewContext("lease-consumer", () => unloads.Value++);
                context = new WeakReference(created);
                return created;
            },
            candidate => candidate.LoadFromAssemblyPath(typeof(Program).Assembly.Location)
                .GetType(typeof(LeaseProbe).FullName!, throwOnError: true)!)
        {
            RequiredIds = ["provider"]
        };
        loader.Load("provider", provider);
        loader.Load("child", child);
        var bound = session ?? throw new InvalidOperationException("The child did not reach binding.");
        var owner = childOwner ?? throw new InvalidOperationException("Missing child generation.");
        using (var view = loader.EnterCallbacks())
            Require(view.Count == 2 && ReferenceEquals(view[0].Owner, owner) &&
                ReferenceEquals(view[0].Instance, bound.Weak.Target),
                "The active view must still hold the real published instance.");
        try { loader.Unload("child"); throw new InvalidDataException("Pending child unexpectedly acknowledged."); }
        catch (InvalidOperationException failure) when (failure.Message.Contains("was not released", StringComparison.Ordinal))
        {
            Require(ReferenceEquals(failure.InnerException, bound.ShutdownFailure),
                "Retirement exception was swallowed or invented.");
        }
        return new PendingLease(loader, owner, bound, bound.Weak,
            context ?? throw new InvalidOperationException("No collectible context was opened."), unloads);
    }

    private sealed class LeaseDroppingSession : IPluginSession<object>
    {
        private object? owned;
        internal Exception? ShutdownFailure { get; }
        internal int Retires { get; private set; }
        internal WeakReference Weak { get; }
        public bool IsRetired { get; set; }

        internal LeaseDroppingSession(Type entryType, bool throwDuringRetire)
        {
            owned = Activator.CreateInstance(entryType, nonPublic: true)
                ?? throw new InvalidOperationException("Failed to instantiate collectible lease probe.");
            Weak = new WeakReference(owned);
            ShutdownFailure = throwDuringRetire ? new InvalidOperationException("retire threw after releasing owned instance") : null;
        }

        public object Enable() => owned ?? throw new InvalidOperationException("Probe already stopped.");

        public void Retire()
        {
            Retires++;
            owned = null;
            if (ShutdownFailure is { } failure) throw failure;
        }
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static WeakReference OpenAndRetireFreshContext(PluginManager<object> loader)
    {
        var context = NewContext("fresh", static () => { });
        var source = new PluginImageSource(() => context, ResolveProbe);
        loader.Load("fresh", source);
        loader.Unload("fresh");
        return new WeakReference(context);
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

    internal static AssemblyLoadContext NewContext(string name, Action unloading)
    {
        var context = new AssemblyLoadContext(name, isCollectible: true);
        context.Unloading += _ => unloading();
        return context;
    }

    internal static Type ResolveProbe(AssemblyLoadContext context) =>
        context.LoadFromAssemblyPath(typeof(Program).Assembly.Location).GetType(typeof(Program).FullName!, throwOnError: true)!;

    internal static void Require(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException(message);
    }

    internal sealed class ProbeSession : IPluginSession<object>
    {
        internal int Enables { get; private set; }
        internal int Retires { get; private set; }
        private bool retired;
        internal Exception? RetirementProbeFailure { get; set; }
        internal Exception? RetirementFailure { get; set; }
        internal bool AcknowledgeDuringRetire { get; set; }
        public bool IsRetired
        {
            get => RetirementProbeFailure is { } failure ? throw failure : retired;
            set => retired = value;
        }
        public object Enable() { Enables++; return this; }
        public void Retire()
        {
            Retires++;
            if (AcknowledgeDuringRetire) retired = true;
            if (RetirementFailure is { } failure) throw failure;
        }
    }
}
