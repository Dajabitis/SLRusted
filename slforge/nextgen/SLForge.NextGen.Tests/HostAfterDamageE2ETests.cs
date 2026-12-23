using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.Host.Loader;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Hosting;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Host-level end-to-end scenarios for D-017: the real unmanaged pre-damage
/// ingress (v2, with a native damage id) runs the NextGen handlers and the
/// production legacy-compat pass, then the real unmanaged post-commit ingress
/// feeds the host's <c>AfterDamage</c> callback. The C# side cannot perform the
/// native health write; each scenario treats "native called the post ingress with
/// this damage id and this applied amount" as the simulated commit boundary. Only
/// the native callback can raise <c>AfterDamage</c>; no scenario lets the pre
/// bridge or the test manufacture it.
/// </summary>
/// <remarks>
/// The host is built with the internal test seam
/// <c>GameHost.ForTests(routes, activateNextGen)</c>, which uses the production
/// bridge/dispatcher construction without a native services table. The test then
/// starts a real managed owner session (cost sink bound, started like the native
/// startup handshake) so the unmanaged ingress function pointers run their real
/// token, route, validation and state checks. Env flags are not consulted by the
/// seam; OFF/ON and route combinations are passed explicitly for determinism.
/// </remarks>
public sealed class HostAfterDamageE2ETests
{
    private const ulong DamageId = 42UL;
    private const string DamageIdText = "native-dmg-00000000000000000042";
    private const double SeedDamage = 10d;
    private const double NextGenDamage = 7d;
    private const double LegacyDamage = 3d;
    private const ulong VictimIncarnation = 100UL;
    private const ulong AttackerIncarnation = 200UL;
    private const int VictimConnection = 5;
    private const uint VictimNetId = 7U;
    private const int VictimPlayerId = 11;
    private const int AttackerConnection = 6;
    private const uint AttackerNetId = 8U;
    private const int AttackerPlayerId = 12;
    private const int KindTag = (int)DamageKind.Firearm;
    private const long VictimRevision = 6L;

    [Test("HostE2E_RealNativePreAndPost_CommittedHit_DispatchesOneAfterDamageWithTheSameNativeId")]
    public void RealNativePreAndPostCommittedHitDispatchesOneAfterDamage()
    {
        GameHost host = GameHost.ForTests(
            GameRouteOptions.BeforeDamage | GameRouteOptions.AfterDamage, activateNextGen: true);
        Assert.NotNull(host.NextGenBeforeDamage, "the ON host activated the pre-damage bridge");
        Assert.NotNull(host.NextGenAfterDamage, "the post route is active only with activation and the post route bit");
        host.Plugins.Load("legacy-probe", E2EProbeSource(typeof(LegacyDamageProbe)));
        var owner = new EventOwner("host-e2e", 1);

        string? preDamageId = null;
        double preSeed = -1d;
        EntityId preVictim = default;
        EntityId preAttacker = default;
        host.NextGenBeforeDamage!.Register(owner, args =>
        {
            preDamageId = args.DamageId;
            preSeed = args.Amount;
            preVictim = args.Victim;
            preAttacker = args.Attacker;
            args.Amount = NextGenDamage;
        }, 0, "pre");

        int postCalls = 0;
        AfterDamageArgs? post = null;
        host.NextGenBeforeDamage!.Bus.SubscribeAfterDamage(owner, args =>
        {
            postCalls++;
            post = args;
        }, 0, "post");

        using var session = new NativeSession(host, expectedActivePlugins: 1);
        var input = new BeforeDamageInputV2
        {
            VictimIncarnation = VictimIncarnation,
            AttackerIncarnation = AttackerIncarnation,
            Victim = VictimConnection,
            VictimNetId = VictimNetId,
            VictimPlayerId = VictimPlayerId,
            Attacker = AttackerConnection,
            AttackerNetId = AttackerNetId,
            AttackerPlayerId = AttackerPlayerId,
            HasAttacker = 1,
            KindTag = KindTag,
            Translation = 0,
            VictimRole = 1,
            VictimIsScp = 0,
            VictimGodMode = 0,
            DamageId = DamageId,
        };
        var proposal = new BeforeDamageProposal { Damage = SeedDamage, Cancelled = 0 };

        int preStatus = session.BeforeWithId(input, ref proposal);

        Assert.Equal((int)DecisionStatus.Ok, preStatus, "the real v2 pre ingress accepts and returns a proposal");
        Assert.Equal(DamageIdText, preDamageId, "the pre handler received the native admission id from the v2 ingress");
        Assert.Equal(SeedDamage, preSeed, "the NextGen handler sees the native seed proposal first");
        Assert.Equal(LegacyDamage, proposal.Damage,
            "the legacy-compat pass ran after NextGen and its amount is the proposal native applies");
        Assert.Equal(0, proposal.Cancelled, "no one vetoed");
        Assert.Equal(0, postCalls, "the pre path never synthesizes AfterDamage, even after a successful proposal");
        Assert.Equal(0, postCalls, "no post callback has run before the native commit boundary");

        // Simulated commit boundary: native has applied the proposal amount and now
        // calls the real post ingress with the native id, the applied amount and the
        // post-commit revision. The host callback turns this into one AfterDamage.
        var committed = new AfterDamagePostV1
        {
            DamageId = DamageId,
            VictimIncarnation = VictimIncarnation,
            AttackerIncarnation = AttackerIncarnation,
            Victim = VictimConnection,
            VictimNetId = VictimNetId,
            VictimPlayerId = VictimPlayerId,
            Attacker = AttackerConnection,
            AttackerNetId = AttackerNetId,
            AttackerPlayerId = AttackerPlayerId,
            HasAttacker = 1,
            KindTag = KindTag,
            Translation = 0,
            Killed = 0,
            OriginalAmount = SeedDamage,
            AppliedAmount = proposal.Damage,
            VictimRevision = VictimRevision,
        };

        int postStatus = session.After(committed);

        Assert.Equal((int)NotificationStatus.Ok, postStatus, "the real post ingress accepts the committed report");
        Assert.Equal(1, postCalls, "exactly one AfterDamage is dispatched for the committed native action");
        Assert.NotNull(post, "a post handler observed the committed snapshot");
        Assert.Equal(DamageIdText, post!.DamageId, "pre and post correlate on the same native admission id");
        Assert.Equal(HostCombatantIdentity.FromHost(VictimConnection, VictimPlayerId, VictimNetId, VictimIncarnation),
            post!.Victim, "the post victim identity is mapped from the same durable fields");
        Assert.Equal(HostCombatantIdentity.FromHost(AttackerConnection, AttackerPlayerId, AttackerNetId, AttackerIncarnation),
            post!.Attacker, "the post attacker identity is mapped from the same durable fields");
        Assert.Equal(preVictim, post!.Victim, "the post victim is the same identity the pre handler saw");
        Assert.Equal(preAttacker, post!.Attacker, "the post attacker is the same identity the pre handler saw");
        Assert.Equal(SeedDamage, post!.OriginalAmount, "the original amount is the native pre-adjust seed");
        Assert.Equal(LegacyDamage, post!.AppliedAmount, "the applied amount is the native committed result, not recomputed");
        Assert.Equal("Firearm", post!.DamageType, "the kind tag is carried as the documented damage type");
        Assert.Equal(VictimRevision, post!.VictimRevision, "the post-commit revision is carried");
        Assert.False(post!.Killed, "the native killed flag is carried; no fake kill was added");
    }

    [Test("HostE2E_PreVeto_NoNativeCommit_NoAfterDamageSynthesized")]
    public void PreVetoNoNativeCommitNoAfterDamage()
    {
        GameHost host = GameHost.ForTests(
            GameRouteOptions.BeforeDamage | GameRouteOptions.AfterDamage, activateNextGen: true);
        host.Plugins.Load("legacy-veto-observer", E2EProbeSource(typeof(LegacyVetoObserverProbe)));
        var owner = new EventOwner("host-e2e", 1);
        int postCalls = 0;
        string? seenId = null;
        host.NextGenBeforeDamage!.Register(owner, args =>
        {
            seenId = args.DamageId;
            args.Cancel("host-e2e-veto");
        }, 0, "veto");
        host.NextGenBeforeDamage!.Bus.SubscribeAfterDamage(owner, _ => postCalls++, 0, "post");

        using var session = new NativeSession(host, expectedActivePlugins: 1);
        var input = PreInput();
        var proposal = new BeforeDamageProposal { Damage = SeedDamage, Cancelled = 0 };
        int preStatus = session.BeforeWithId(input, ref proposal);

        Assert.Equal((int)DecisionStatus.Ok, preStatus, "a veto is still an accepted decision returned to native");
        Assert.Equal(1, proposal.Cancelled, "the NextGen veto is returned to native as cancelled");
        Assert.Equal(5d, proposal.Damage,
            "the legacy observer ran after the veto and saw IsCancelled=true (5), not an unvetoed event (7)");
        Assert.Equal(DamageIdText, seenId, "the veto handler saw the same native admission id");
        Assert.Equal(0, postCalls, "a vetoed action never raises AfterDamage from the host pre path");

        // Native does not commit a cancelled action, so no post callback is sent.
        // The absence above, plus the dispatcher tests, establish there is no
        // C#-side synthesis on the cancel path.
        Assert.Equal(0, postCalls, "no AfterDamage exists for a cancelled action without a native commit");
    }

    [Test("HostE2E_SuccessfulPreProposal_WithoutCommittedCallback_NoAfterDamage")]
    public void SuccessfulPreProposalWithoutCommittedCallbackNoAfterDamage()
    {
        GameHost host = GameHost.ForTests(
            GameRouteOptions.BeforeDamage | GameRouteOptions.AfterDamage, activateNextGen: true);
        host.Plugins.Load("legacy-probe", E2EProbeSource(typeof(LegacyDamageProbe)));
        var owner = new EventOwner("host-e2e", 1);
        int postCalls = 0;
        host.NextGenBeforeDamage!.Register(owner, args => args.Amount = NextGenDamage, 0, "pre");
        host.NextGenBeforeDamage!.Bus.SubscribeAfterDamage(owner, _ => postCalls++, 0, "post");

        using var session = new NativeSession(host, expectedActivePlugins: 1);
        var input = PreInput();
        var proposal = new BeforeDamageProposal { Damage = SeedDamage, Cancelled = 0 };
        int preStatus = session.BeforeWithId(input, ref proposal);

        Assert.Equal((int)DecisionStatus.Ok, preStatus, "the proposal was accepted");
        Assert.Equal(LegacyDamage, proposal.Damage, "the legacy pass produced the value native would try to apply");
        Assert.Equal(0, proposal.Cancelled, "the action was not vetoed");
        Assert.Equal(0, postCalls,
            "a failed, stale or otherwise uncommitted native hit sends no post callback and the host synthesizes none");
    }

    [Test("HostE2E_DuplicateNativePostCallback_IsDeliveredOnceWithTheFirstSnapshot")]
    public void DuplicateNativePostCallbackIsDeliveredOnce()
    {
        GameHost host = GameHost.ForTests(
            GameRouteOptions.BeforeDamage | GameRouteOptions.AfterDamage, activateNextGen: true);
        host.Plugins.Load("legacy-probe", E2EProbeSource(typeof(LegacyDamageProbe)));
        var owner = new EventOwner("host-e2e", 1);
        int postCalls = 0;
        AfterDamageArgs? post = null;
        host.NextGenBeforeDamage!.Register(owner, args => args.Amount = NextGenDamage, 0, "pre");
        host.NextGenBeforeDamage!.Bus.SubscribeAfterDamage(owner, args =>
        {
            postCalls++;
            post = args;
        }, 0, "post");

        using var session = new NativeSession(host, expectedActivePlugins: 1);
        var input = PreInput();
        var proposal = new BeforeDamageProposal { Damage = SeedDamage, Cancelled = 0 };
        Assert.Equal((int)DecisionStatus.Ok, session.BeforeWithId(input, ref proposal), "pre proposal accepted");
        AfterDamagePostV1 committed = PostWire(proposal.Damage);

        int first = session.After(committed);
        int second = session.After(committed);

        Assert.Equal((int)NotificationStatus.Ok, first, "the first committed callback is accepted");
        Assert.Equal((int)NotificationStatus.Ok, second,
            "a repeated native callback is absorbed without turning the final commit into a host error");
        Assert.Equal(1, postCalls, "the duplicate damage id is delivered to post handlers only once");
        Assert.NotNull(post, "the first snapshot was observed");
        Assert.Equal(DamageIdText, post!.DamageId, "the delivered snapshot is for the native admission id");
        Assert.Equal(LegacyDamage, post!.AppliedAmount, "the delivered snapshot is the committed amount");
    }

    [Test("HostE2E_PostHandlerFault_CommitStaysOk_LaterPostHandlerRuns")]
    public void PostHandlerFaultCommitStaysOkLaterHandlerRuns()
    {
        GameHost host = GameHost.ForTests(
            GameRouteOptions.BeforeDamage | GameRouteOptions.AfterDamage, activateNextGen: true);
        host.Plugins.Load("legacy-probe", E2EProbeSource(typeof(LegacyDamageProbe)));
        var owner = new EventOwner("host-e2e", 1);
        int observerCalls = 0;
        AfterDamageArgs? observed = null;
        host.NextGenBeforeDamage!.Register(owner, _ => { }, 0, "pre");
        host.NextGenBeforeDamage!.Bus.SubscribeAfterDamage(owner, _ =>
            throw new InvalidOperationException("post handler fault"), 0, "throwing-post");
        host.NextGenBeforeDamage!.Bus.SubscribeAfterDamage(owner, args =>
        {
            observerCalls++;
            observed = args;
        }, 10, "observer");

        using var session = new NativeSession(host, expectedActivePlugins: 1);
        var input = PreInput();
        var proposal = new BeforeDamageProposal { Damage = SeedDamage, Cancelled = 0 };
        Assert.Equal((int)DecisionStatus.Ok, session.BeforeWithId(input, ref proposal), "pre proposal accepted");
        AfterDamagePostV1 committed = PostWire(proposal.Damage);

        int status = session.After(committed);

        Assert.Equal((int)NotificationStatus.Ok, status,
            "a post-handler fault does not turn the already-final native commit into a host error");
        Assert.Equal(1, observerCalls, "the remaining post handler still runs after the fault");
        Assert.NotNull(observed, "the observer captured the committed snapshot");
        Assert.Equal(DamageIdText, observed!.DamageId, "the isolated handler still received the correct native id");
        Assert.Equal(LegacyDamage, observed!.AppliedAmount, "the isolated handler still received the committed amount");
    }

    [Test("HostE2E_AfterDamageRouteOff_NoDispatcher_AndLegacyPreStillAppliesSeed")]
    public void AfterDamageRouteOffNoDispatcherAndLegacyPreStillAppliesSeed()
    {
        GameHost host = GameHost.ForTests(GameRouteOptions.BeforeDamage, activateNextGen: false);
        Assert.Null(host.NextGenBeforeDamage, "the NextGen pre bridge is off without activation");
        Assert.Null(host.NextGenAfterDamage, "no post dispatcher exists without activation");
        host.Plugins.Load("legacy-probe", E2EProbeSource(typeof(LegacyDamageProbe)));

        using var session = new NativeSession(host, expectedActivePlugins: 1);
        var input = PreInput();
        var proposal = new BeforeDamageProposal { Damage = SeedDamage, Cancelled = 0 };
        int preStatus = session.BeforeWithId(input, ref proposal);

        Assert.Equal((int)DecisionStatus.Ok, preStatus, "the OFF legacy pre route still returns an Ok proposal");
        Assert.Equal(LegacyDamage, proposal.Damage, "the OFF legacy subscriber still changes the proposal");
        Assert.Equal(0, proposal.Cancelled, "the OFF path invents no veto");

        int postStatus = session.After(PostWire(proposal.Damage));

        Assert.Equal((int)NotificationStatus.HostError, postStatus,
            "the native post route is closed when the AfterDamage route/dispatcher is off; nothing is dispatched");
        Assert.Null(host.NextGenAfterDamage, "no dispatcher was lazily created by the OFF post callback");
    }

    [Test("HostE2E_PostRouteWithoutActivation_NoDispatcher_AndPreOnWithoutPostRoute_NoDispatcher")]
    public void PostRouteWithoutActivationOrPreOnlyHasNoDispatcher()
    {
        GameHost postOnly = GameHost.ForTests(GameRouteOptions.AfterDamage, activateNextGen: false);
        Assert.Null(postOnly.NextGenBeforeDamage, "the post route alone does not activate the pre bridge");
        Assert.Null(postOnly.NextGenAfterDamage, "an inactive pre path never enables the post dispatcher");
        AfterDamagePostV1 postOnlyWire = UnsafePostWire();
        Assert.False(postOnly.Notifications.AfterDamage(in postOnlyWire),
            "the managed post callback cannot dispatch when no dispatcher exists");

        GameHost bothRoutesOff = GameHost.ForTests(
            GameRouteOptions.BeforeDamage | GameRouteOptions.AfterDamage, activateNextGen: false);
        Assert.Null(bothRoutesOff.NextGenBeforeDamage,
            "OFF keeps the legacy path even when both route bits are captured");
        Assert.Null(bothRoutesOff.NextGenAfterDamage, "OFF advertises/activates no NextGen post route");
        AfterDamagePostV1 bothOffWire = UnsafePostWire();
        Assert.False(bothRoutesOff.Notifications.AfterDamage(in bothOffWire),
            "OFF never creates the post dispatcher");

        GameHost preOnly = GameHost.ForTests(GameRouteOptions.BeforeDamage, activateNextGen: true);
        Assert.NotNull(preOnly.NextGenBeforeDamage, "the pre route activates the bridge");
        Assert.Null(preOnly.NextGenAfterDamage,
            "an active pre route without the captured AfterDamage route bit still has no post dispatcher");

        // Seam fact to cross-check against event-runtime's route matrix: activation
        // plus the AfterDamage route bit builds the dispatcher even when the
        // BeforeDamage route bit is absent. GetGameEvents must then hide the
        // appended rows, and native startup refuses an explicit private-after
        // request unless both appended callbacks exist, so this combination is not
        // reachable through a valid startup handshake.
        GameHost afterOnlyActivated = GameHost.ForTests(GameRouteOptions.AfterDamage, activateNextGen: true);
        Assert.NotNull(afterOnlyActivated.NextGenBeforeDamage,
            "activation creates the pre bridge even when the BeforeDamage route is not enabled");
        Assert.NotNull(afterOnlyActivated.NextGenAfterDamage,
            "the seam builds the dispatcher from activation plus the AfterDamage route bit alone");
        var owner = new EventOwner("host-e2e", 1);
        int calls = 0;
        afterOnlyActivated.NextGenBeforeDamage!.Bus.SubscribeAfterDamage(owner, _ => calls++, 0, "post");
        AfterDamagePostV1 afterOnlyWire = UnsafePostWire();
        Assert.True(afterOnlyActivated.Notifications.AfterDamage(in afterOnlyWire),
            "the managed post callback dispatches when the seam built the dispatcher");
        Assert.Equal(1, calls, "the dispatcher built from the AfterDamage route alone delivers a post");
    }

    private static BeforeDamageInputV2 PreInput() => new()
    {
        VictimIncarnation = VictimIncarnation,
        AttackerIncarnation = AttackerIncarnation,
        Victim = VictimConnection,
        VictimNetId = VictimNetId,
        VictimPlayerId = VictimPlayerId,
        Attacker = AttackerConnection,
        AttackerNetId = AttackerNetId,
        AttackerPlayerId = AttackerPlayerId,
        HasAttacker = 1,
        KindTag = KindTag,
        Translation = 0,
        VictimRole = 1,
        VictimIsScp = 0,
        VictimGodMode = 0,
        DamageId = DamageId,
    };

    private static AfterDamagePostV1 PostWire(double appliedAmount) => new()
    {
        DamageId = DamageId,
        VictimIncarnation = VictimIncarnation,
        AttackerIncarnation = AttackerIncarnation,
        Victim = VictimConnection,
        VictimNetId = VictimNetId,
        VictimPlayerId = VictimPlayerId,
        Attacker = AttackerConnection,
        AttackerNetId = AttackerNetId,
        AttackerPlayerId = AttackerPlayerId,
        HasAttacker = 1,
        KindTag = KindTag,
        Translation = 0,
        Killed = 0,
        OriginalAmount = SeedDamage,
        AppliedAmount = appliedAmount,
        VictimRevision = VictimRevision,
    };

    /// <summary>A post report used only to prove a closed/unactivated route refuses it.</summary>
    private static AfterDamagePostV1 UnsafePostWire() => new()
    {
        DamageId = DamageId + 1UL,
        Victim = VictimConnection,
        HasAttacker = 0,
        KindTag = KindTag,
        OriginalAmount = SeedDamage,
        AppliedAmount = SeedDamage,
        VictimRevision = VictimRevision,
    };

    private static PluginImageSource E2EProbeSource(Type type)
    {
        byte[] image = File.ReadAllBytes(type.Assembly.Location);
        string name = type.FullName!;
        return new PluginImageSource(
            () => new E2EProbeLoadContext(),
            context =>
            {
                using var stream = new MemoryStream(image, writable: false);
                return context.LoadFromStream(stream).GetType(name, throwOnError: true)!;
            });
    }

    private sealed class E2EProbeLoadContext : AssemblyLoadContext
    {
        public E2EProbeLoadContext() : base(isCollectible: true)
        {
        }
    }

    private static unsafe class NativeCostCallbacks
    {
        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        public static void Sink(nuint token, byte* id, int idLength, byte* name, int nameLength, ulong elapsedNs)
        {
            // Best-effort cost attribution; the host post path does not depend on it.
        }
    }

    /// <summary>
    /// Starts a real managed owner for the unmanaged ingress calls: binds the native
    /// cost sink, begins the owner like the native startup handshake and completes
    /// startup, so route, token and readiness checks in the ingress run for real.
    /// Disposal stops the host and removes the owner token.
    /// </summary>
    private sealed class NativeSession : IDisposable
    {
        private static int nextToken = 0x7000;
        private readonly nint token;
        private bool started;
        private bool disposed;

        public NativeSession(GameHost host, int expectedActivePlugins)
        {
            token = (nint)Interlocked.Increment(ref nextToken);
            var costs = new NativePluginCost();
            bool begun = false;
            try
            {
                unsafe
                {
                    GameOwnerStatus bound = costs.Bind(1, &NativeCostCallbacks.Sink);
                    if (bound != GameOwnerStatus.Ok)
                        throw new InvalidOperationException("the test native cost sink was not bound: " + bound);
                    ManagedEventOwner owner = ManagedEventOwner.BeginStart(token, host, costs);
                    begun = true;
                    // CompleteStart returns the live roster count by contract: each E2E test
                    // seeds one real legacy probe, so the startup handshake must report it.
                    int active = owner.CompleteStart();
                    if (active != expectedActivePlugins)
                        throw new InvalidOperationException(
                            $"unexpected active plugin count during test startup: {active}, expected {expectedActivePlugins}");
                    started = true;
                }
            }
            catch
            {
                if (begun) ManagedEventOwner.StopHost(token);
                throw;
            }
        }

        public unsafe int BeforeWithId(BeforeDamageInputV2 input, ref BeforeDamageProposal proposal)
        {
            BeforeDamageInputV2 copy = input;
            BeforeDamageProposal result = proposal;
            delegate* unmanaged[Cdecl]<nint, BeforeDamageInputV2*, BeforeDamageProposal*, int> ingress =
                &GameIngress.BeforeDamageWithId;
            int status = ingress(token, &copy, &result);
            proposal = result;
            return status;
        }

        public unsafe int After(AfterDamagePostV1 post)
        {
            AfterDamagePostV1 copy = post;
            delegate* unmanaged[Cdecl]<nint, AfterDamagePostV1*, int> ingress = &GameIngress.AfterDamage;
            return ingress(token, &copy);
        }

        public void Dispose()
        {
            if (disposed) return;
            disposed = true;
            if (started)
            {
                GameOwnerStatus status = ManagedEventOwner.StopHost(token);
                Assert.Equal(GameOwnerStatus.Ok, status, "the test native owner stops cleanly");
            }
        }
    }
}
