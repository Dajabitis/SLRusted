using SLForge.SDK.Plugin;

namespace SLForge.TestFixtures;

public sealed class MixedProbe : Plugin
{
    int generation;
    int owner;
    CancellationToken lease;

    public override void OnEnabled()
    {
        owner = Environment.CurrentManagedThreadId;
        lease = LifetimeToken;
        CheckLease(false);
        var log = GetLog();
        generation = 1 + (File.Exists(log) ? File.ReadLines(log).Count(row =>
            row.EndsWith("\tenable", StringComparison.Ordinal)) : 0);
        Mark("enable");
        _ = Events.Server.WaitingForPlayersEntered(ev =>
        {
            CheckLease(false);
            if (!TryPostToOwner(() =>
                {
                    CheckLease(false);
#if FIXTURE_PRIVATE_CONTRACT
                    MarkPrivateContract();
#endif
                    Mark($"scene:{ev.SceneId}");
                }))
                throw new InvalidOperationException("Mixed fixture event owner work not accepted.");
        });
        var pending = RunOnServerAsync(() =>
        {
            CheckLease(false);
            Mark("owner-work");
        });
        if (pending.IsCompleted) throw new InvalidOperationException("Expected pending owner work.");
        Mark("owner-work-enqueued");
#if FIXTURE_PRIVATE_CONTRACT
        var context = System.Runtime.Loader.AssemblyLoadContext.GetLoadContext(typeof(MixedProbe).Assembly)
            ?? throw new InvalidOperationException("Mixed fixture has no load context.");
        if (!context.IsCollectible ||
            context.Assemblies.Any(assembly => assembly.GetName().Name is "MixedDependency" or "MixedDependencyFacade"))
            throw new InvalidOperationException("Private reference was not lazy in the collectible fixture context.");
        Mark("private-not-yet-loaded");
#endif

        if (Id is "mixed.fail")
            throw new InvalidOperationException("SLFORGE_MIXED_FIXTURE_INTENTIONAL_ENABLE_FAILURE");
    }

#if FIXTURE_PRIVATE_CONTRACT
    // Do not JIT the private AssemblyRef consumer during OnEnabled. The host
    // fixture replaces the on-disk provider before the first scene dispatch.
    [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.NoInlining)]
    void MarkPrivateContract() =>
        Mark("private-contract:" + MixedDependencyFacade.VersionMarker.FullIdentityWitness());
#endif

    public override void OnDisabled()
    {
        CheckLease(true);
        Mark("disable");
    }

    void CheckLease(bool retired)
    {
        if (owner != Environment.CurrentManagedThreadId || lease != LifetimeToken ||
            !lease.CanBeCanceled || lease.IsCancellationRequested != retired)
            throw new InvalidOperationException("Mixed fixture owner or generation lease mismatch.");
    }

    string GetLog() => Path.Combine(DataDirectory ??
        throw new InvalidOperationException("Mixed fixture data scope missing."), "activation.tsv");

    void Mark(string row)
    {
        var path = GetLog();
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.AppendAllText(path, $"{Id}\t{generation}\t{row}\n");
    }
}
