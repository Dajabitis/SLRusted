using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Hosting;
using SLForge.NextGen.Runtime.Results;
using SLForge.Testing;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Tests for the C# side of the native post-commit ingress: exactly one
/// <c>AfterDamage</c> dispatch per committed action, driven by the native post
/// callback (D-017). The tests construct the arguments that callback carries and
/// pass them to the production dispatcher; they do not run game logic. The
/// before-damage bridge is proved side-effect free for AfterDamage by the last
/// test, so a post event can only start at the ingress.
/// </summary>
public sealed class AfterDamageIngressTests
{
    private static readonly EntityId Victim = new(101);
    private static readonly EntityId Attacker = new(202);

    [Test("AfterDamageIngress_CommittedCallback_RunsPostHandlerOnceWithNativeSnapshot")]
    public void CommittedCallbackRunsHandlerOnceWithNativeSnapshot()
    {
        var harness = new AfterDamageIngressHarness();
        var observed = new List<AfterDamageArgs>();
        harness.Subscribe(new EventOwner("post-probe", 1), args => observed.Add(args), 0, "capture");

        AfterDamageArgs committed = AfterDamageIngressHarness.CommittedArgs(
            "native-damage-1", Victim, Attacker, originalAmount: 40d, appliedAmount: 25d,
            damageType: "Bullet", victimRevision: 9, killed: true);
        AfterDamageDispatchResult result = harness.DispatchCommitted(committed);

        Assert.True(result.Dispatched, "the native post callback dispatches the post event");
        Assert.False(result.Duplicate, "the first dispatch for this damage id is not a duplicate");
        Assert.Equal(OperationStatus.Applied, result.Status, "the dispatch reports its typed status");
        Assert.Equal(1, result.HandlerInvocations, "one post handler ran");
        Assert.Equal(0, result.HandlerFaults, "no handler faulted");
        Assert.Equal(1, observed.Count, "AfterDamage is dispatched exactly once for the committed action");

        AfterDamageArgs snapshot = observed[0];
        Assert.Equal("native-damage-1", snapshot.DamageId, "the native damage id correlates the post event");
        Assert.Equal(Victim, snapshot.Victim, "victim identity is the native committed victim");
        Assert.Equal(Attacker, snapshot.Attacker, "attacker identity is the native committed attacker");
        Assert.Equal(40d, snapshot.OriginalAmount, "the pre-adjust amount comes from the native commit");
        Assert.Equal(25d, snapshot.AppliedAmount, "the applied amount is the native committed amount, not recomputed");
        Assert.Equal("Bullet", snapshot.DamageType, "the damage type is preserved");
        Assert.Equal(9L, snapshot.VictimRevision, "the post-commit victim revision is carried");
        Assert.True(snapshot.Killed, "the native killed flag is carried");
    }

    [Test("AfterDamageIngress_RepeatedDamageId_IsSuppressed_AndHandlerDoesNotRunAgain")]
    public void RepeatedDamageIdIsSuppressed()
    {
        var harness = new AfterDamageIngressHarness();
        int calls = 0;
        harness.Subscribe(new EventOwner("post-probe", 1), _ => calls++, 0, "capture");
        AfterDamageArgs args = AfterDamageIngressHarness.CommittedArgs(
            "native-damage-dup", Victim, Attacker, 10d, 10d, "Blunt", 4, false);

        AfterDamageDispatchResult first = harness.DispatchCommitted(args);
        AfterDamageDispatchResult second = harness.DispatchCommitted(args);

        Assert.True(first.Dispatched, "the first callback dispatches");
        Assert.True(second.Duplicate, "a repeated damage id is recognised as a duplicate");
        Assert.False(second.Dispatched, "the duplicate does not dispatch again");
        Assert.Equal(0, second.HandlerInvocations, "no handler runs for the duplicate");
        Assert.Equal(OperationStatus.Duplicate, second.Status, "the duplicate result is typed explicitly");
        Assert.Equal(1, calls, "the handler observed the committed action exactly once");
    }

    [Test("AfterDamageIngress_DistinctDamageIds_EachDispatchOnce_NoDoubleDelivery")]
    public void DistinctDamageIdsEachDispatchOnce()
    {
        var harness = new AfterDamageIngressHarness();
        var ids = new List<string>();
        harness.Subscribe(new EventOwner("post-probe", 1), args => ids.Add(args.DamageId), 0, "capture");
        AfterDamageArgs first = AfterDamageIngressHarness.CommittedArgs(
            "native-damage-a", Victim, Attacker, 10d, 10d, "Blunt", 1, false);
        AfterDamageArgs second = AfterDamageIngressHarness.CommittedArgs(
            "native-damage-b", Victim, EntityId.None, 5d, 2d, "Fall", 2, false);

        AfterDamageDispatchResult firstResult = harness.DispatchCommitted(first);
        AfterDamageDispatchResult secondResult = harness.DispatchCommitted(second);

        Assert.True(firstResult.Dispatched && secondResult.Dispatched, "each distinct committed damage dispatches once");
        Assert.False(firstResult.Duplicate || secondResult.Duplicate, "distinct ids are not treated as duplicates");
        Assert.SequenceEqual(new[] { "native-damage-a", "native-damage-b" }, ids,
            "each committed action delivers its own after event exactly once");
    }

    [Test("AfterDamageIngress_HandlerFault_IsIsolated_CommitFinal_AndLaterHandlersStillRun")]
    public void HandlerFaultIsIsolatedAndLaterHandlersStillRun()
    {
        var harness = new AfterDamageIngressHarness();
        int observerCalls = 0;
        harness.Subscribe(new EventOwner("post-probe", 1), _ => throw new InvalidOperationException("post fault"),
            0, "throwing-post");
        harness.Subscribe(new EventOwner("post-probe", 1), _ => observerCalls++, 10, "observer");

        // The post-event bus reports isolated handler exceptions as faults; a
        // configured failure callback is not exposed by the dispatcher, so assert the
        // handler-count contract and the observer's continued execution here.
        AfterDamageDispatchResult result = harness.DispatchCommitted(AfterDamageIngressHarness.CommittedArgs(
            "native-damage-fault", Victim, Attacker, 10d, 10d, "Blunt", 3, false));

        Assert.True(result.Dispatched, "a post-handler fault cannot undo the already-committed native action");
        Assert.Equal(2, result.HandlerInvocations, "both post handlers are invoked");
        Assert.Equal(1, result.HandlerFaults, "the throwing handler is counted as a fault");
        Assert.Equal(1, observerCalls, "the remaining post handler still runs after the fault");
        Assert.Equal(OperationStatus.Applied, result.Status, "the committed action remains applied");
    }

    [Test("AfterDamageIngress_NoDispatchFromBeforeDamage_OnlyTheCommittedCallbackRaisesAfter")]
    public void NoDispatchFromBeforeDamageOnlyTheCommittedCallbackRaisesAfter()
    {
        var bus = new EventBus();
        var bridge = new ProposalOnlyBeforeDamageBridge(bus);
        var ingress = new AfterDamageIngressHarness(bus);
        var owner = new EventOwner("post-probe", 1);
        int preCalls = 0;
        int postCalls = 0;
        bridge.Register(owner, args => { preCalls++; args.Amount = 8d; }, 0, "pre");
        ingress.Subscribe(owner, _ => postCalls++, 0, "post");

        BeforeDamageProposalResult proposal = bridge.Propose(
            Victim, Attacker, seedAmount: 10d, seedCancelled: false, damageType: "Bullet", damageId: "native-damage-e2e");
        Assert.True(proposal.Succeeded, "the pre-damage proposal is accepted");
        Assert.Equal(8d, proposal.Damage, "the pre handler's adjustment is the proposal");
        Assert.Equal(1, preCalls, "the pre handler ran once");
        Assert.Equal(0, postCalls, "the proposal-only bridge does not dispatch AfterDamage before any native commit");

        AfterDamageDispatchResult result = ingress.DispatchCommitted(AfterDamageIngressHarness.CommittedArgs(
            "native-damage-e2e", Victim, Attacker, 10d, 8d, "Bullet", 2, false));

        Assert.True(result.Dispatched, "the native post callback drives the single post dispatch");
        Assert.Equal(1, postCalls, "AfterDamage fires exactly once, only after the committed callback");
    }
}
