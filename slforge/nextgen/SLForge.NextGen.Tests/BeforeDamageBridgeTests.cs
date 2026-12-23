using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Hosting;
using SLForge.NextGen.Runtime.Results;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Proposal-only BeforeDamage bridge tests without the Greenfield host. They pin the
/// semantics the host relies on: passive pass-through, veto stickiness, sentinel and
/// zero amounts, fault isolation, and typed failures that keep the native seed.
/// </summary>
public sealed class BeforeDamageBridgeTests
{
    private static readonly EntityId Victim = new(101);
    private static readonly EntityId Attacker = new(202);

    [Test("Bridge_SeedCancelled_ReachesHandlers_AndStaysCancelled_AfterAmountAdjust")]
    public void SeedCancelledIsVisibleAndSticky()
    {
        var bus = new EventBus();
        var bridge = new ProposalOnlyBeforeDamageBridge(bus);
        var owner = new EventOwner("pre-probe", 1);
        bool handlerSawCancelled = false;
        int calls = 0;
        bus.SubscribeBeforeDamage(owner, (_, args) =>
        {
            calls++;
            handlerSawCancelled = args.IsCancelled;
            args.Amount = 5d;
        }, 0, "observe");

        BeforeDamageProposalResult result = bridge.Propose(Victim, Attacker, 10d, true, "bullet");

        Assert.True(result.Succeeded, "a seeded native veto still yields a valid proposal");
        Assert.Equal(OperationStatus.Applied, result.Status, "success reports the applied proposal status");
        Assert.True(handlerSawCancelled, "handlers see the native veto that was already decided");
        Assert.True(result.Cancelled, "the seeded veto is sticky even though the handler only changed the amount");
        Assert.Equal(5d, result.Damage, "the handler's amount adjustment is preserved");
        Assert.Equal(1, calls, "the handler ran once");
        Assert.Equal(1, result.HandlerInvocations, "one accepted invocation");
        Assert.Equal(0, result.HandlerFaults, "no faults");
    }

    [Test("Bridge_UntouchedSeedSentinelsAndZero_PassThrough_Unchanged")]
    public void SentinelsAndZeroPassThrough()
    {
        var bus = new EventBus();
        var bridge = new ProposalOnlyBeforeDamageBridge(bus);
        int calls = 0;
        bus.SubscribeBeforeDamage(new EventOwner("pre-probe", 1), (_, _) => calls++, 0, "passive");

        BeforeDamageProposalResult minusOne = bridge.Propose(Victim, Attacker, -1d, false, "bullet");
        BeforeDamageProposalResult zero = bridge.Propose(Victim, Attacker, 0d, false, "bullet");

        Assert.True(minusOne.Succeeded, "the native -1 sentinel is legal when no handler edits it");
        Assert.Equal(-1d, minusOne.Damage, "the -1 sentinel is never clamped to zero");
        Assert.False(minusOne.Cancelled, "the passive handler did not veto");
        Assert.True(zero.Succeeded, "zero damage is a legal proposal");
        Assert.Equal(0d, zero.Damage, "zero is preserved exactly");
        Assert.Equal(2, calls, "each proposal dispatch runs the handler once");
    }

    [Test("Bridge_HandlerFault_IsIsolated_Counted_WhileAnotherHandlerStillAdjusts")]
    public void HandlerFaultIsIsolated()
    {
        var bus = new EventBus();
        var bridge = new ProposalOnlyBeforeDamageBridge(bus);
        bus.SubscribeBeforeDamage(new EventOwner("faulty", 1), (_, _) => throw new InvalidOperationException("boom"), 10, "panic");
        bus.SubscribeBeforeDamage(new EventOwner("adjuster", 1), (_, args) => args.Amount = 4d, 0, "adjust");

        BeforeDamageProposalResult result = bridge.Propose(Victim, Attacker, 10d, false, "bullet");

        Assert.True(result.Succeeded, "one handler's fault must not fail the whole proposal");
        Assert.Equal(4d, result.Damage, "the later healthy handler's adjustment still applies");
        Assert.Equal(2, result.HandlerInvocations, "both handlers were invoked");
        Assert.Equal(1, result.HandlerFaults, "the fault is reported separately, not hidden");
        Assert.False(result.Cancelled, "neither handler vetoed");
    }

    [Test("Bridge_DepthOverflow_ReturnsCallbackDepthExceeded_WithUnchangedSeed")]
    public void DepthOverflowFailsTyped()
    {
        var bus = new EventBus();
        var bridge = new ProposalOnlyBeforeDamageBridge(bus);
        BeforeDamageProposalResult? nested = null;
        int handlerRuns = 0;
        bus.SubscribeBeforeDamage(new EventOwner("nest", 1), (_, args) =>
        {
            handlerRuns++;
            if (bus.DispatchDepth < EventBus.MaxDispatchDepth)
            {
                bus.BeforeDamage.Dispatch(args);
            }
            else
            {
                // At the deepest legal handler depth, the bridge's own dispatch is refused.
                nested = bridge.Propose(Victim, Attacker, 10d, false, "bullet", "nested");
            }
        }, 0, "nest");

        bus.BeforeDamage.Dispatch(new BeforeDamageArgs("outer", Victim, Attacker, 10d, "bullet"));

        Assert.NotNull(nested, "the deepest handler reached the bridge");
        Assert.False(nested!.Succeeded, "a refused dispatch must not look like an accepted proposal");
        Assert.Equal(OperationStatus.CallbackDepthExceeded, nested.Status, "the failure status is typed");
        Assert.Equal(10d, nested.Damage, "the seed amount is returned unchanged");
        Assert.False(nested.Cancelled, "the seed cancellation is returned unchanged");
        Assert.Equal(EventBus.MaxDispatchDepth, handlerRuns, "the handler ran at every permitted depth before refusal");
    }

    [Test("Bridge_InvalidHandlerAmount_ReturnsValidationFailed_WithUnchangedSeed")]
    public void InvalidHandlerAmountFailsTyped()
    {
        double[] invalidAmounts = { double.NaN, double.PositiveInfinity, -1d, ProposalOnlyBeforeDamageBridge.MaxDamageAmount + 1d };
        foreach (double invalidAmount in invalidAmounts)
        {
            var bus = new EventBus();
            var bridge = new ProposalOnlyBeforeDamageBridge(bus);
            bus.SubscribeBeforeDamage(new EventOwner("poison", 1), (_, args) => args.Amount = invalidAmount, 0, "poison");

            BeforeDamageProposalResult result = bridge.Propose(Victim, Attacker, 10d, false, "bullet");

            Assert.False(result.Succeeded, $"a handler-changed amount of {invalidAmount} must be rejected");
            Assert.Equal(OperationStatus.ValidationFailed, result.Status, "the failure is a validation error, not a silent pass");
            Assert.Equal(10d, result.Damage, "the invalid proposal never reaches native code; the seed is returned");
            Assert.False(result.Cancelled, "the seed cancellation is returned unchanged");
        }
    }

    [Test("Bridge_RevokedOwner_IsSkipped_AndTheSeedProposalPassesThrough")]
    public void RevokedOwnerIsSkipped()
    {
        var bus = new EventBus();
        var bridge = new ProposalOnlyBeforeDamageBridge(bus);
        var owner = new EventOwner("retired", 1);
        int calls = 0;
        bus.SubscribeBeforeDamage(owner, (_, args) => { calls++; args.Amount = 5d; }, 0, "gone");
        bus.RevokeOwner(owner);

        BeforeDamageProposalResult result = bridge.Propose(Victim, Attacker, 10d, false, "bullet");

        Assert.True(result.Succeeded, "no handler is not an error");
        Assert.Equal(0, calls, "a revoked owner's handler never runs");
        Assert.Equal(0, result.HandlerInvocations, "no accepted invocation is reported");
        Assert.Equal(10d, result.Damage, "the untouched seed passes through");
        Assert.False(result.Cancelled, "the seed cancellation is returned unchanged");
    }
}
