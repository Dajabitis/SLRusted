using System.Runtime.Loader;
using SLForge.Host.Loader;
using static SLForge.Greenfield.Tests.Program;

namespace SLForge.Greenfield.Tests;

internal static class LoaderHardeningContracts
{
    internal static void ProcessWideContextCustody()
    {
        int resolves = 0, objectBinds = 0, sameTypeBinds = 0, stringBinds = 0, unloads = 0;
        var session = new ProbeSession();
        var first = new PluginManager<object>((owner, _) =>
        {
            objectBinds++;
            Require(owner.Id == "first", "Unexpected owner for the first manager.");
            return session;
        });
        var sameType = new PluginManager<object>((_, _) =>
        {
            sameTypeBinds++;
            return new ProbeSession { IsRetired = true };
        });
        var otherContract = new PluginManager<string>((_, _) =>
        {
            stringBinds++;
            return new StringProbeSession();
        });
        var context = NewContext("process-wide-custody", () => unloads++);
        Type? cachedEntry = null;
        var image = new PluginImageSource(() => context, candidate =>
        {
            resolves++;
            return cachedEntry ??= ResolveProbe(candidate);
        });

        first.Load("first", image);
        PluginGeneration owner;
        using (var view = first.EnterCallbacks()) owner = view[0].Owner;
        RejectReuse(sameType, "same-type-active");
        RejectReuse(otherContract, "other-contract-active");
        try { first.Unload("first"); throw new InvalidDataException("Expected unacknowledged retirement."); }
        catch (InvalidOperationException failure) when (failure.Message.Contains("was not released", StringComparison.Ordinal)) { }
        RejectReuse(sameType, "same-type-pending");
        RejectReuse(otherContract, "other-contract-pending");
        session.IsRetired = true;
        first.CompleteRetirement(owner);
        RejectReuse(sameType, "same-type-released");
        RejectReuse(otherContract, "other-contract-released");
        Require(resolves == 1 && objectBinds == 1 && sameTypeBinds == 0 && stringBinds == 0 && unloads == 1 &&
            !first.HasPendingRetirements,
            "A context claimed by one manager reached another manager's resolution, binding or unload.");

        sameType.Load("fresh", new PluginImageSource(
            () => NewContext("fresh-after-custody", static () => { }), ResolveProbe));
        Require(sameTypeBinds == 1, "A fresh context was refused after an unrelated manager's claim.");
        sameType.Unload("fresh");
        Console.WriteLine("PASS: process-wide context custody rejects reuse across managers and closed plugin contracts");

        void RejectReuse<T>(PluginManager<T> manager, string id) where T : class
        {
            try
            {
                manager.Load(id, image);
                throw new InvalidDataException("A process-wide claimed context was accepted by another manager.");
            }
            catch (InvalidOperationException failure) when (failure.Message == "Package must return a fresh collectible load context.") { }
        }
    }

    internal static void InvalidContextRejectedBeforeClaim()
    {
        const string freshContextRequired = "Package must return a fresh collectible load context.";
        int resolves = 0, binds = 0;
        var loader = new PluginManager<object>((_, _) =>
        {
            binds++;
            return new ProbeSession();
        });

        var nullImage = new PluginImageSource(() => null!, _ =>
        {
            resolves++;
            return typeof(LoaderHardeningContracts);
        });
        Reject(nullImage, freshContextRequired, "null context");

        var nonCollectible = new AssemblyLoadContext("non-collectible", isCollectible: false);
        var nonCollectibleImage = new PluginImageSource(() => nonCollectible, _ =>
        {
            resolves++;
            return typeof(LoaderHardeningContracts);
        });
        Reject(nonCollectibleImage, freshContextRequired, "non-collectible context");
        Reject(nonCollectibleImage, freshContextRequired, "repeated non-collectible context");
        Require(resolves == 0 && binds == 0, "An invalid context reached resolution or binding.");
        using (var view = loader.EnterCallbacks()) Require(view.Count == 0, "An invalid context admitted a generation.");

        int foreignResolves = 0, foreignUnloads = 0;
        var foreign = NewContext("foreign-entry", () => foreignUnloads++);
        var foreignImage = new PluginImageSource(() => foreign, _ =>
        {
            foreignResolves++;
            return typeof(LoaderHardeningContracts);
        });
        Reject(foreignImage, "Entry type does not belong to the supplied load context.", "entry outside supplied context");
        Require(foreignResolves == 1 && foreignUnloads == 1 && binds == 0,
            "A foreign entry rejected after resolution was not unloaded exactly once.");
        using (var view = loader.EnterCallbacks()) Require(view.Count == 0, "A foreign entry admitted a generation.");
        Console.WriteLine("PASS: null, non-collectible and foreign-entry contexts are rejected before activation");

        void Reject(PluginImageSource source, string message, string reason)
        {
            try { loader.Load("invalid", source); throw new InvalidDataException($"Invalid context accepted: {reason}."); }
            catch (InvalidOperationException failure) when (failure.Message == message) { }
        }
    }

    internal static void OwnerThreadEnforcement()
    {
        const string idleOwnerRequired = "Lifecycle changes require the idle owner thread.";
        var session = new ProbeSession { IsRetired = true };
        var loader = new PluginManager<object>((_, _) => session);
        loader.Load("active", new PluginImageSource(() => NewContext("owner-active", static () => { }), ResolveProbe));
        PluginGeneration owner;
        using (var view = loader.EnterCallbacks())
        {
            Require(view.Count == 1, "Owner setup did not activate.");
            owner = view[0].Owner;
        }

        int offThreadOpens = 0;
        bool offThreadSeal = true;
        OnOtherThread(() =>
        {
            ExpectInvalid(() => loader.Load("off-thread", new PluginImageSource(
                () => { offThreadOpens++; return NewContext("off-thread", static () => { }); }, ResolveProbe)),
                idleOwnerRequired, "Load");
            ExpectInvalid(() => loader.Unload("active"), idleOwnerRequired, "Unload");
            ExpectInvalid(() => loader.Reload("active", new PluginImageSource(
                () => { offThreadOpens++; return NewContext("off-thread-reload", static () => { }); }, ResolveProbe)),
                idleOwnerRequired, "Reload");
            ExpectInvalid(() => loader.StopAll(), idleOwnerRequired, "StopAll");
            ExpectInvalid(() => loader.CompleteRetirement(owner), idleOwnerRequired, "CompleteRetirement");
            ExpectInvalid(() => { using var view = loader.EnterCallbacks(); },
                "Plugin callbacks require the owner thread.", "EnterCallbacks");
            ExpectInvalid(() => loader.LoadDiscovered("off-thread", [], () =>
            {
                offThreadOpens++;
                return new PluginImageSource(() => throw new InvalidOperationException("Unexpected ALC creation."),
                    _ => throw new InvalidOperationException("Unexpected resolution."));
            }), idleOwnerRequired, "LoadDiscovered");
            ExpectInvalid(() => { _ = loader.HasPendingRetirements; },
                "Retirement state belongs to the owner thread.", "HasPendingRetirements");
            offThreadSeal = loader.TrySealEmptyRoster();
        });
        Require(offThreadOpens == 0 && !offThreadSeal && session.Enables == 1 && session.Retires == 0,
            "An off-thread lifecycle or status call opened, activated, retired or sealed the roster.");
        using (var view = loader.EnterCallbacks())
            Require(view.Count == 1 && ReferenceEquals(view[0].Owner, owner) && ReferenceEquals(view[0].Instance, session),
                "Off-thread lifecycle calls mutated the active roster.");
        loader.Unload("active");
        Require(session.Retires == 1 && loader.TrySealEmptyRoster(),
            "Owner thread could not finish lifecycle operations after off-thread refusals.");
        Console.WriteLine("PASS: off-thread lifecycle, callback, discovery and retirement-status operations are refused without mutation");
    }

    internal static void SealedRosterRejectsDiscoveredBeforeOpen()
    {
        var loader = new PluginManager<object>((_, _) => throw new InvalidOperationException("Unexpected bind."));
        Require(loader.TrySealEmptyRoster(), "Fresh empty roster did not seal.");
        int opens = 0;
        var source = new PluginImageSource(
            () => throw new InvalidOperationException("Unexpected ALC creation."),
            _ => throw new InvalidOperationException("Unexpected resolution."));
        PluginImageSource Open()
        {
            opens++;
            return source;
        }

        var sealedFailure = Observe(() => loader.LoadDiscovered("late", [], Open));
        Require(sealedFailure is InvalidOperationException &&
            sealedFailure.Message == "This empty plugin roster is sealed.",
            "A sealed roster did not refuse discovered loading before opening.");
        Require(opens == 0, "A sealed roster opened or resolved a discovered package.");

        var dependencyFailure = Observe(() => loader.LoadDiscovered("late-dependency", ["missing-provider"], Open));
        Require(dependencyFailure is InvalidOperationException dependency &&
            dependency.Message == "Required plugin 'missing-provider' was not activated.",
            "Discovery dependency qualification no longer precedes the sealed refusal.");
        Require(opens == 0, "A failed dependency qualification still opened a package.");
        using (var view = loader.EnterCallbacks()) Require(view.Count == 0, "Sealed discovery activated a generation.");
        Console.WriteLine("PASS: sealed roster refuses discovered loading before package open while keeping dependency qualification");
    }

    internal static void ReentrantDiscoveryKeepsQualificationPrecedence()
    {
        var provider = new ProbeSession { IsRetired = true };
        var loader = new PluginManager<object>((owner, _) => owner.Id == "provider"
            ? provider : throw new InvalidOperationException("Unexpected bind."));
        loader.Load("provider", new PluginImageSource(
            () => NewContext("discovery-provider", static () => { }), ResolveProbe));
        int opens = 0;
        var source = new PluginImageSource(
            () => throw new InvalidOperationException("Unexpected ALC creation."),
            _ => throw new InvalidOperationException("Unexpected resolution."));
        PluginImageSource Open()
        {
            opens++;
            return source;
        }

        using (var outer = loader.EnterCallbacks())
        {
            var missing = Observe(() => loader.LoadDiscovered("dependent", ["absent"], Open));
            Require(missing is InvalidOperationException &&
                missing.Message == "Required plugin 'absent' was not activated.",
                "Reentrant dependency qualification diagnostic changed.");
            Require(opens == 0, "Reentrant dependency failure still opened a package.");

            var busy = Observe(() => loader.LoadDiscovered("nested", [], Open));
            Require(busy is InvalidOperationException &&
                busy.Message == "Lifecycle changes require the idle owner thread.",
                "Reentrant reported load was not refused as idle-owner-required.");
            Require(opens == 1, "Reentrant valid qualification did not reach package opening before refusal.");
            Require(outer.Count == 1 && outer[0].Owner.Id == "provider",
                "Reentrant discovery changed the outer callback scope or activated a package.");
        }
        using (var view = loader.EnterCallbacks())
            Require(view.Count == 1 && view[0].Owner.Id == "provider", "Reentrant discovery mutated the roster.");
        loader.StopAll();
        Console.WriteLine("PASS: reentrant discovery keeps dependency qualification before idle-owner refusal and outer scope intact");
    }

    internal static void RollbackSourceFailureIsReported()
    {
        int oldOpens = 0, oldUnloads = 0, replacementUnloads = 0, binds = 0;
        var replacementFailure = new InvalidDataException("fixture replacement bind failure");
        var rollbackFailure = new InvalidOperationException("fixture rollback source failure");
        var oldSession = new ProbeSession { IsRetired = true };
        var oldSource = new PluginImageSource(
            () =>
            {
                if (++oldOpens > 1) throw rollbackFailure;
                return NewContext("rollback-old", () => oldUnloads++);
            }, ResolveProbe);
        var replacement = new PluginImageSource(
            () => NewContext("rollback-replacement", () => replacementUnloads++), ResolveProbe);
        var loader = new PluginManager<object>((_, entry) =>
        {
            binds++;
            string name = AssemblyLoadContext.GetLoadContext(entry.Assembly)!.Name!;
            if (name == "rollback-replacement") throw replacementFailure;
            return oldSession;
        });

        loader.Load("stable", oldSource);
        var failure = Observe(() => loader.Reload("stable", replacement));
        Require(failure is AggregateException both &&
            both.Message.Contains("Replacement and rollback both failed.", StringComparison.Ordinal) &&
            both.InnerExceptions.Count == 2 && ReferenceEquals(both.InnerExceptions[0], replacementFailure) &&
            ReferenceEquals(both.InnerExceptions[1], rollbackFailure),
            "Rollback source failure did not preserve both errors in order.");
        Require(oldOpens == 2 && binds == 2 && oldSession.Enables == 1 && oldSession.Retires == 1 &&
            oldUnloads == 1 && replacementUnloads == 1 && !loader.HasPendingRetirements,
            "Failed rollback leaked a context, repeated retirement or retained pending state.");
        using (var view = loader.EnterCallbacks()) Require(view.Count == 0, "A failed rollback left a published generation.");
        loader.StopAll();
        Require(loader.TrySealEmptyRoster(), "Failed rollback left the roster non-empty.");
        Console.WriteLine("PASS: rollback source failure aggregates replacement and rollback errors without leaking contexts");
    }

    internal static void PreviousRetirementFaultAfterAcknowledgementRestoresFreshGeneration()
    {
        var retireFailure = new InvalidOperationException("fixture retirement failed after acknowledgement");
        int oldOpens = 0;
        var unloaded = new List<string>();
        var sessions = new List<ProbeSession>();
        var oldSource = new PluginImageSource(
            () =>
            {
                string name = $"ack-old-{++oldOpens}";
                return NewContext(name, () => unloaded.Add(name));
            }, ResolveProbe);
        var replacement = new PluginImageSource(
            () => NewContext("ack-replacement", () => unloaded.Add("ack-replacement")), ResolveProbe);
        var loader = new PluginManager<object>((_, _) =>
        {
            var session = new ProbeSession { IsRetired = true };
            sessions.Add(session);
            return session;
        });

        loader.Load("stable", oldSource);
        PluginGeneration firstOwner;
        using (var view = loader.EnterCallbacks()) firstOwner = view[0].Owner;
        var first = sessions[0];
        first.IsRetired = false;
        first.AcknowledgeDuringRetire = true;
        first.RetirementFailure = retireFailure;
        var failure = Observe(() => loader.Reload("stable", replacement));
        Require(failure is InvalidOperationException &&
            failure.Message.Contains("fresh generation", StringComparison.Ordinal) &&
            ReferenceEquals(failure.InnerException, retireFailure),
            "Retirement fault after acknowledgement did not restore a fresh generation and preserve the cause.");
        Require(first.Retires == 1 && sessions.Count == 2 &&
            unloaded.SequenceEqual(["ack-old-1", "ack-replacement"]),
            "Retirement fault recovery unloaded or bound an unexpected context.");
        using (var view = loader.EnterCallbacks())
            Require(view.Count == 1 && view[0].Owner.Id == "stable" && view[0].Owner.Number > firstOwner.Number &&
                !ReferenceEquals(view[0].Instance, first),
                "Rollback after acknowledged retirement reused the old generation or instance.");
        loader.StopAll();
        Require(sessions[1].Retires == 1 &&
            unloaded.SequenceEqual(["ack-old-1", "ack-replacement", "ack-old-2"]) && !loader.HasPendingRetirements,
            "Restored fresh generation did not retire cleanly.");
        Console.WriteLine("PASS: retirement fault after acknowledgement restores a fresh generation and preserves the original failure");
    }

    private static void OnOtherThread(Action action)
    {
        Exception? failure = null;
        var thread = new Thread(() =>
        {
            try { action(); }
            catch (Exception error) { failure = error; }
        });
        thread.Start();
        thread.Join();
        if (failure is not null) throw new Exception("Off-owner-thread contract probe failed.", failure);
    }

    private static void ExpectInvalid(Action action, string message, string operation)
    {
        try { action(); throw new InvalidDataException($"{operation} was accepted off the owner thread."); }
        catch (InvalidOperationException failure) when (failure.Message == message) { }
    }

    private static Exception Observe(Action action)
    {
        try { action(); }
        catch (Exception failure) { return failure; }
        throw new InvalidOperationException("Missing expected refusal.");
    }

    private sealed class StringProbeSession : IPluginSession<string>
    {
        public bool IsRetired => true;
        public string Enable() => "plugin";
        public void Retire() { }
    }
}
