using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Direct AfterDamage depth-overflow regression. The post phase shares the bus
/// re-entrancy counter with the pre phase. When a post handler keeps dispatching
/// AfterDamage synchronously, the 33rd nested dispatch must be refused: the
/// <see cref="AfterDamageDispatch.DepthExceeded"/> flag is set, no handler and no
/// fault is recorded for the refused depth, and the counter unwinds to zero.
/// This is the EventBus half of the truncation contract the damage pipeline maps
/// to <c>DamageOutcome.PostDispatchTruncated</c>.
/// </summary>
public sealed class PostDispatchDepthTests
{
    private static AfterDamageArgs NewArgs() =>
        new("dmg-depth", new EntityId(42), new EntityId(7), 10d, 10d, "bullet", 1, killed: false);

    [Test("AC-POST-04 AfterDamage_NestedDispatchAtDepth33_IsTruncated_NoHandlerNoFault_AndDepthUnwinds")]
    public void AfterDamage_NestedDispatchAtDepth33_IsTruncated_NoHandlerNoFault_AndDepthUnwinds()
    {
        var bus = new EventBus();
        var owner = new EventOwner("alpha", 1);
        var handlerRuns = 0;
        var maxHandlerDepth = 0;
        var truncatedSeen = 0;
        var truncatedDepth = 0;
        var truncatedInvocations = -1;
        var truncatedFaults = -1;

        bus.SubscribeAfterDamage(owner, args =>
        {
            handlerRuns++;
            var depth = bus.DispatchDepth;
            maxHandlerDepth = Math.Max(maxHandlerDepth, depth);
            var nested = bus.AfterDamage.Dispatch(args);
            if (nested.DepthExceeded)
            {
                truncatedSeen++;
                truncatedDepth = depth + 1;
                truncatedInvocations = nested.Invocations.Count;
                truncatedFaults = nested.Faults.Count;
            }
        }, 0, "recurse");

        var root = bus.AfterDamage.Dispatch(NewArgs());

        Assert.False(root.DepthExceeded, "the root dispatch at depth 1 is admitted");
        Assert.Equal(1, root.Invocations.Count, "the root dispatch invoked the handler once");
        Assert.Empty(root.Faults, "no fault is recorded for the normal recursion");
        Assert.Equal(EventBus.MaxDispatchDepth, handlerRuns,
            "the handler runs at depths 1..32 and is never invoked at depth 33");
        Assert.Equal(EventBus.MaxDispatchDepth, maxHandlerDepth,
            "the deepest handler observed runs at the maximum admitted depth");
        Assert.Equal(1, truncatedSeen, "exactly the depth-33 dispatch is refused");
        Assert.Equal(EventBus.MaxDispatchDepth + 1, truncatedDepth, "the refused dispatch was at depth 33");
        Assert.Equal(0, truncatedInvocations, "the refused dispatch invoked no handler");
        Assert.Equal(0, truncatedFaults, "the refused dispatch recorded no fault");
        Assert.Equal(0, bus.DispatchDepth, "the shared dispatch depth unwinds to zero after the overflow");
    }

    [Test("AC-POST-04 AfterDamage_HandlerFaultInsideNestedDispatch_IsIsolated_WhileDepthUnwinds")]
    public void AfterDamage_HandlerFaultInsideNestedDispatch_IsIsolated_WhileDepthUnwinds()
    {
        var bus = new EventBus();
        var owner = new EventOwner("alpha", 1);
        var calls = 0;

        bus.SubscribeAfterDamage(owner, _ =>
        {
            calls++;
            throw new InvalidOperationException("post handler fault");
        }, 0, "throwing");

        var result = bus.AfterDamage.Dispatch(NewArgs());

        Assert.Equal(0, result.Invocations.Count(i => i.Outcome == HandlerOutcome.Completed),
            "the faulting handler is not recorded as completed");
        Assert.Equal(1, result.Faults.Count, "the post-handler exception is isolated as a fault");
        Assert.Equal(1, calls, "the handler was invoked once");
        Assert.Equal(0, bus.DispatchDepth, "the depth counter unwinds even when a handler throws");
    }

    [Test("Boundary_PipelinePostDepth_AtMostEqualsAdmittedPreDepth_SoFlagIsUnreachableFromOneApply")]
    public void Boundary_PipelinePostDepth_AtMostEqualsAdmittedPreDepth_SoFlagIsUnreachableFromOneApply()
    {
        // This is a boundary/audit test, not a positive PostDispatchTruncated test.
        // In the current pipeline a single ApplyDamage calls DispatchBeforeDamage and
        // (after it has fully unwound) DispatchAfterDamage on the same bus. Because
        // the pre dispatch is refused once its depth would be 33, the post dispatch
        // of a committed action can never be at depth 33 either. The only other way
        // the pipeline sets PostDispatchTruncated is an owner-thread violation raised
        // by the post dispatch, which cannot be produced after a valid admission on
        // the same thread. This test pins the boundary that makes the flag
        // unreachable through the public pipeline API today.
        var world = new FakeDamageWorld().Seed(new EntityId(42), health: 100d, generation: 1);
        var bus = new EventBus();
        var pipeline = new DamagePipeline(bus, world);
        var owner = new EventOwner("alpha", 1);
        var postCalls = 0;
        AfterDamageDispatch? deepest = null;

        bus.SubscribeAfterDamage(owner, args =>
        {
            postCalls++;
            var depth = bus.DispatchDepth;
            if (depth < EventBus.MaxDispatchDepth)
            {
                bus.AfterDamage.Dispatch(args);
            }
            else
            {
                deepest = bus.AfterDamage.Dispatch(args); // depth 33: refused
            }
        }, 0, "depth-probe");

        var outcome = pipeline.ApplyDamage(new DamageRequest
        {
            DamageId = "dmg-boundary",
            Attacker = new EntityId(7),
            Victim = new EntityId(42),
            VictimGeneration = 1,
            Amount = 10d,
            DamageType = "bullet",
        });

        Assert.True(outcome.IsSuccess, "the action commits before the handler recurses");
        Assert.True(outcome.Value!.Committed, "the commit stands");
        Assert.Equal(EventBus.MaxDispatchDepth, postCalls,
            "the handler recurses at every admitted depth (1..32); the depth-33 dispatch is refused");
        Assert.NotNull(deepest, "the handler reached the depth-33 boundary");
        Assert.True(deepest!.DepthExceeded, "the manually nested depth-33 dispatch is refused");
        Assert.False(outcome.Value.PostDispatchTruncated,
            "the pipeline's own post dispatch at depth 1 is not truncated; the flag is not reachable from one ApplyDamage");
        Assert.Equal(0, bus.DispatchDepth, "depth unwinds after the pipeline returns");
    }
}
