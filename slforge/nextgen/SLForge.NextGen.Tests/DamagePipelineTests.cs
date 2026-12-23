using System.Threading;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Commands;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Revisions;
using SLForge.NextGen.Runtime.Results;
using SLForge.NextGen.Runtime.Threading;

namespace SLForge.NextGen.Tests;

/// <summary>
/// End-to-end tests of the damage vertical slice: owner-thread admission, synchronous
/// deterministic BeforeDamage handlers, staged rollback and exception isolation,
/// sticky cancellation, final-proposal validation, one commit, and the read-only
/// AfterDamage phase. Revision/generation races live in DamageRevisionTests and
/// payload immutability checks in DamageImmutabilityTests.
/// </summary>
public sealed class DamagePipelineTests
{
    private static readonly EntityId VictimId = new(42);
    private static readonly EntityId AttackerId = new(7);

    private static (FakeDamageWorld World, EventBus Bus, DamagePipeline Pipeline) Create()
    {
        var world = new FakeDamageWorld().Seed(VictimId, health: 100d, generation: 1, revision: 0, roundEpoch: 0);
        var bus = new EventBus();
        return (world, bus, new DamagePipeline(bus, world));
    }

    private static DamageRequest Request(
        double amount = 25d,
        long generation = 1,
        string damageType = "bullet",
        Revision? expectedRevision = null,
        long? roundEpoch = null,
        string? damageId = "dmg-test-1") =>
        new()
        {
            DamageId = damageId,
            Attacker = AttackerId,
            Victim = VictimId,
            VictimGeneration = generation,
            Amount = amount,
            DamageType = damageType,
            ExpectedRevision = expectedRevision,
            ExpectedRoundEpoch = roundEpoch,
        };

    [Test("AC-PRE-01 AC-PRE-02 AC-POST-01 AC-POST-03 AC-POST-04 PositiveDamage_CommitsOnce_ThenPostsCommittedSnapshotSynchronously")]
    public void PositiveDamage_CommitsOnce_ThenPostsCommittedSnapshotSynchronously()
    {
        var (world, bus, pipeline) = Create();
        var owner = new EventOwner("alpha", 1);
        var sequence = new List<string>();
        var beforeCalls = 0;
        var afterCalls = 0;
        double postHealth = -1d;
        long postRevision = -1L;

        bus.SubscribeBeforeDamage(owner, _ =>
        {
            beforeCalls++;
            sequence.Add("before");
        }, 0, "positive-before");
        bus.SubscribeAfterDamage(owner, args =>
        {
            afterCalls++;
            sequence.Add("after");
            postHealth = world.HealthOf(VictimId);
            postRevision = world.MutationCount;
        }, 0, "positive-after");

        var outcome = pipeline.ApplyDamage(Request());

        Assert.True(outcome.IsSuccess, "a valid damage applies");
        Assert.Equal(OperationStatus.Applied, outcome.Status, "terminal status is Applied");
        Assert.NotNull(outcome.Value, "the applied outcome carries its payload");
        Assert.Equal("dmg-test-1", outcome.Value!.DamageId, "the request damage id is echoed");
        Assert.True(outcome.Value.Committed, "the outcome records the commit");
        Assert.Equal(25d, outcome.Value.OriginalAmount, "original request amount is preserved");
        Assert.Equal(25d, outcome.Value.AppliedAmount, "applied amount equals the requested amount");
        Assert.Equal(new Revision(1), outcome.Value.Revision, "the revision advanced by one");
        Assert.Equal(1, beforeCalls, "the pre handler ran once");
        Assert.Equal(1, afterCalls, "the post handler ran once");
        Assert.Equal(1, world.MutationCount, "the world committed exactly once");
        Assert.Equal(1, world.ApplyAttempts, "the pipeline attempted the commit exactly once");
        Assert.Equal(75d, world.HealthOf(VictimId), "health was reduced by the applied amount");
        Assert.Equal(new Revision(1), world.RevisionOf(VictimId), "the world revision advanced once");
        Assert.SequenceEqual(new[] { "before", "after" }, sequence, "the pre phase completes before the post phase");
        Assert.Equal(75d, postHealth, "the post handler observes the already-committed state");
        Assert.Equal(1L, postRevision, "exactly one mutation is visible during the post phase");
        Assert.Equal(1, outcome.Value.BeforeHandlers.Count, "the outcome records the pre handler");
        Assert.Equal(1, outcome.Value.AfterHandlers.Count, "the outcome records the post handler");
        Assert.Equal(0, outcome.Value.Faults.Count, "no handler faulted");
    }

    [Test("AC-PRE-02 AmountModification_FinalAmountAndTypeAreCommitted_RequestIsNotMutated")]
    public void AmountModification_FinalAmountAndTypeAreCommitted_RequestIsNotMutated()
    {
        var (world, bus, pipeline) = Create();
        var owner = new EventOwner("alpha", 1);
        var modified = Request();
        double postApplied = -1d;
        string? postType = null;

        bus.SubscribeBeforeDamage(owner, args =>
        {
            args.Amount = 40d; // AmountModification
            args.DamageType = "fire";
        }, 0, "modifier");
        bus.SubscribeAfterDamage(owner, args =>
        {
            postApplied = args.AppliedAmount;
            postType = args.DamageType;
        }, 0, "observer");

        var outcome = pipeline.ApplyDamage(modified);

        Assert.True(outcome.IsSuccess, "the modified proposal commits");
        Assert.Equal(25d, outcome.Value!.OriginalAmount, "outcome keeps the original amount");
        Assert.Equal(40d, outcome.Value.AppliedAmount, "the post-handler amount is committed");
        Assert.Equal("fire", outcome.Value.DamageType, "the post-handler damage type is committed");
        Assert.Equal(25d, modified.Amount, "the caller's request is never mutated");
        Assert.Equal("bullet", modified.DamageType, "the caller's damage type is never mutated");
        Assert.Equal(60d, world.HealthOf(VictimId), "health reflects the modified amount");
        Assert.Equal(40d, postApplied, "the post event reports the applied amount");
        Assert.Equal("fire", postType, "the post event reports the final damage type");
        Assert.Equal(1, world.CommitRequests.Count, "one commit request was sent");
        Assert.Equal(40d, world.CommitRequests[0].Amount, "the world received the final amount");
        Assert.Equal("fire", world.CommitRequests[0].DamageType, "the world received the final type");
    }

    [Test("AC-PRE-02 AC-POST-01 NoPostForCancelled_CancellationLeavesWorldUntouched_AndRaisesNoAfterDamage")]
    public void NoPostForCancelled_CancellationLeavesWorldUntouched_AndRaisesNoAfterDamage()
    {
        var (world, bus, pipeline) = Create();
        var owner = new EventOwner("alpha", 1);
        var postCalls = 0;
        var secondSawCancelled = false;

        bus.SubscribeBeforeDamage(owner, args => args.Cancel("immune"), priority: 10, handlerName: "veto");
        bus.SubscribeBeforeDamage(owner, args =>
        {
            secondSawCancelled = args.IsCancelled;
            args.Amount = 999d;
            args.IsAllowed = true; // canonical no-op: cannot un-cancel
        }, priority: 0, handlerName: "after-veto");
        bus.SubscribeAfterDamage(owner, _ => postCalls++, 0, "post");

        var outcome = pipeline.ApplyDamage(Request());

        Assert.False(outcome.IsSuccess, "a cancelled action is not a success");
        Assert.Equal(OperationStatus.Cancelled, outcome.Status, "terminal status is Cancelled");
        Assert.Equal(ErrorCode.Cancelled, outcome.Error!.Code, "the error is typed as Cancelled");
        Assert.True(outcome.Value!.WasCancelled, "the outcome records the veto");
        Assert.Equal("immune", outcome.Value.CancelReason, "the first cancellation reason is retained");
        Assert.False(outcome.Value.Committed, "nothing was committed");
        Assert.Equal(0d, outcome.Value.AppliedAmount, "no damage was applied");
        Assert.True(secondSawCancelled, "a later handler sees the sticky cancellation");
        Assert.Equal(0, postCalls, "no AfterDamage event is raised for a cancelled action");
        Assert.Equal(0, world.ApplyAttempts, "the world was never asked to commit");
        Assert.Equal(0, world.MutationCount, "the world did not change");
        Assert.Equal(0, world.CommitRequests.Count, "no commit request was prepared");
        Assert.Equal(100d, world.HealthOf(VictimId), "health is unchanged");
        Assert.Equal(new Revision(0), world.RevisionOf(VictimId), "the revision is unchanged");
        Assert.Equal(0, outcome.Value.AfterHandlers.Count, "the outcome records no post handlers");
        Assert.True(outcome.Value.BeforeHandlers.Count == 2, "both pre handlers were dispatched in order");
    }

    [Test("AC-PRE-02 StickyCancel_FirstReasonWins_EvenWhenALaterHandlerRequestedAnother")]
    public void StickyCancel_FirstReasonWins_EvenWhenALaterHandlerRequestedAnother()
    {
        var (world, bus, pipeline) = Create();
        var owner = new EventOwner("alpha", 1);
        var postCalls = 0;

        bus.SubscribeBeforeDamage(owner, args => args.Cancel("first"), 20, "first");
        bus.SubscribeBeforeDamage(owner, args => args.Cancel("second"), 10, "second");
        bus.SubscribeAfterDamage(owner, _ => postCalls++, 0, "post");

        var outcome = pipeline.ApplyDamage(Request());

        Assert.Equal(OperationStatus.Cancelled, outcome.Status, "the action is cancelled");
        Assert.Equal("first", outcome.Value!.CancelReason, "the first cancellation reason is sticky");
        Assert.Equal(0, postCalls, "no post event after a veto");
        Assert.Equal(0, world.ApplyAttempts, "no world write after a veto");
        Assert.Equal(100d, world.HealthOf(VictimId), "health is unchanged");
    }

    [Test("AC-PRE-05 Rollback_And_ExceptionIsolation_FaultingHandlerRevertsAmountTypeAndCancel_OthersContinue")]
    public void Rollback_And_ExceptionIsolation_FaultingHandlerRevertsAmountTypeAndCancel_OthersContinue()
    {
        var (world, bus, pipeline) = Create();
        var owner = new EventOwner("alpha", 1);
        var observedAmount = -1d;
        var observedType = "<unset>";
        var observedCancelled = true;
        var laterCalls = 0;

        bus.SubscribeBeforeDamage(owner, args =>
        {
            args.Amount = 77d;
            args.DamageType = "poison";
            args.Cancel("poisoned");
            throw new InvalidOperationException("handler blew up mid-proposal");
        }, priority: 20, handlerName: "faulty");
        bus.SubscribeBeforeDamage(owner, args =>
        {
            laterCalls++;
            observedAmount = args.Amount;
            observedType = args.DamageType;
            observedCancelled = args.IsCancelled;
            args.Amount += 5d; // accepted change on top of the rolled-back baseline
        }, priority: 0, handlerName: "healthy");

        var outcome = pipeline.ApplyDamage(Request());

        Assert.True(outcome.IsSuccess, "the action still succeeds after one isolated handler fault");
        Assert.Equal(25d, observedAmount, "amount mutations from the faulted handler were rolled back");
        Assert.Equal("bullet", observedType, "type mutations from the faulted handler were rolled back");
        Assert.False(observedCancelled, "a cancellation requested by the faulted handler was rolled back");
        Assert.Equal(1, laterCalls, "the remaining handler was still invoked");
        Assert.Equal(30d, outcome.Value!.AppliedAmount, "the healthy handler's accepted change commits");
        Assert.Equal(1, outcome.Value.Faults.Count, "the fault is recorded");
        Assert.Equal("faulty", outcome.Value.Faults[0].HandlerName, "the fault names the offending handler");
        Assert.True(outcome.Value.Faults[0].Exception is InvalidOperationException, "the original exception is preserved");
        Assert.True(outcome.Value.BeforeHandlers[0].Outcome == HandlerOutcome.Faulted, "the first invocation is marked Faulted");
        Assert.True(outcome.Value.BeforeHandlers[1].Outcome == HandlerOutcome.Completed, "the healthy invocation completed");
        Assert.Equal(70d, world.HealthOf(VictimId), "only the accepted 30 damage was applied");
        Assert.Equal(1, world.MutationCount, "exactly one commit");
    }

    [Test("AC-POST-04 ExceptionIsolation_AfterHandlerFault_DoesNotUndoCommit_AndRemainingPostHandlersRun")]
    public void ExceptionIsolation_AfterHandlerFault_DoesNotUndoCommit_AndRemainingPostHandlersRun()
    {
        var (world, bus, pipeline) = Create();
        var owner = new EventOwner("alpha", 1);
        var afterCalls = 0;
        double observedHealth = -1d;

        bus.SubscribeAfterDamage(owner, _ => throw new InvalidOperationException("post handler failed"), priority: 20, handlerName: "faulty-post");
        bus.SubscribeAfterDamage(owner, _ =>
        {
            afterCalls++;
            observedHealth = world.HealthOf(VictimId);
        }, priority: 0, handlerName: "healthy-post");

        var outcome = pipeline.ApplyDamage(Request());

        Assert.True(outcome.IsSuccess, "the commit stands even though a post handler threw");
        Assert.Equal(OperationStatus.Applied, outcome.Status, "terminal status remains Applied");
        Assert.Equal(1, afterCalls, "the remaining post handler still ran");
        Assert.Equal(75d, observedHealth, "the post handler saw the committed state");
        Assert.Equal(1, world.MutationCount, "the commit was not rolled back");
        Assert.Equal(75d, world.HealthOf(VictimId), "world health is the committed value");
        Assert.Equal(1, outcome.Value!.Faults.Count, "the post fault is recorded");
        Assert.Equal("faulty-post", outcome.Value.Faults[0].HandlerName, "the fault names the post handler");
        Assert.Equal(2, outcome.Value.AfterHandlers.Count, "both post invocations are recorded");
        Assert.True(outcome.Value.AfterHandlers[0].Outcome == HandlerOutcome.Faulted, "the faulting invocation is marked Faulted");
    }

    [Test("AC-PRE-03 InvalidFinalAmount_IsTypedValidationFailure_NoCommitAndNoPost")]
    public void InvalidFinalAmount_IsTypedValidationFailure_NoCommitAndNoPost()
    {
        var (world, bus, pipeline) = Create();
        var owner = new EventOwner("alpha", 1);
        var postCalls = 0;

        bus.SubscribeBeforeDamage(owner, args => args.Amount = -5d, 0, "invalid-amount");
        bus.SubscribeAfterDamage(owner, _ => postCalls++, 0, "post");

        var outcome = pipeline.ApplyDamage(Request());

        Assert.False(outcome.IsSuccess, "a negative final amount is rejected");
        Assert.Equal(OperationStatus.ValidationFailed, outcome.Status, "typed validation failure");
        Assert.Equal(ErrorCode.ValidationFailed, outcome.Error!.Code, "error code is ValidationFailed");
        Assert.False(outcome.Value!.Committed, "nothing was committed");
        Assert.Equal(0, world.ApplyAttempts, "the validator gate stopped the world call");
        Assert.Equal(0, world.MutationCount, "world state is unchanged");
        Assert.Equal(100d, world.HealthOf(VictimId), "health is unchanged");
        Assert.Equal(0, postCalls, "no post event on validation failure");
        Assert.Equal(0, outcome.Value.AfterHandlers.Count, "no post handlers recorded");
    }

    [Test("AC-PRE-03 InvalidFinalDamageType_IsTypedValidationFailure_NoCommitAndNoPost")]
    public void InvalidFinalDamageType_IsTypedValidationFailure_NoCommitAndNoPost()
    {
        var (world, bus, pipeline) = Create();
        var owner = new EventOwner("alpha", 1);
        var postCalls = 0;

        bus.SubscribeBeforeDamage(owner, args => args.DamageType = string.Empty, 0, "invalid-type");
        bus.SubscribeAfterDamage(owner, _ => postCalls++, 0, "post");

        var outcome = pipeline.ApplyDamage(Request());

        Assert.False(outcome.IsSuccess, "an empty final damage type is rejected");
        Assert.Equal(OperationStatus.ValidationFailed, outcome.Status, "typed validation failure");
        Assert.Equal(ErrorCode.ValidationFailed, outcome.Error!.Code, "error code is ValidationFailed");
        Assert.Equal(0, world.ApplyAttempts, "no world commit attempt");
        Assert.Equal(0, postCalls, "no post event");
        Assert.Equal(100d, world.HealthOf(VictimId), "health is unchanged");
    }

    [Test("AC-PRE-01 OwnerThread_OffOwnerApplyDamage_IsRejectedBeforeAnyReadOrHandler")]
    public void OwnerThread_OffOwnerApplyDamage_IsRejectedBeforeAnyReadOrHandler()
    {
        var world = new FakeDamageWorld().Seed(VictimId, health: 100d, generation: 1, revision: 0);
        var guard = OwnerThreadGuard.Capture("owner");
        var bus = new EventBus(guard);
        var pipeline = new DamagePipeline(bus, world, ownerThread: guard);
        var owner = new EventOwner("alpha", 1);
        var preCalls = 0;
        var postCalls = 0;
        bus.SubscribeBeforeDamage(owner, _ => preCalls++, 0, "pre");
        bus.SubscribeAfterDamage(owner, _ => postCalls++, 0, "post");

        OperationOutcome<DamageOutcome>? observed = null;
        var thread = new Thread(() => observed = pipeline.ApplyDamage(Request()));
        thread.Start();
        thread.Join();

        Assert.NotNull(observed, "the foreign thread got a typed result, not an exception");
        Assert.False(observed!.IsSuccess, "off-owner work is not applied");
        Assert.Equal(OperationStatus.Rejected, observed.Status, "off-owner work is rejected");
        Assert.Equal(ErrorCode.OwnerThreadViolation, observed.Error!.Code, "typed OwnerThreadViolation");
        Assert.NotNull(observed.Value, "the outcome payload is available for diagnostics");
        Assert.False(observed.Value!.Committed, "nothing was committed");
        Assert.Equal(0, preCalls, "no pre handler ran off the owner thread");
        Assert.Equal(0, postCalls, "no post handler ran off the owner thread");
        Assert.Equal(0, world.ReadCount, "the world was not even read off the owner thread");
        Assert.Equal(0, world.ApplyAttempts, "no commit attempt off the owner thread");
        Assert.Equal(100d, world.HealthOf(VictimId), "health is unchanged");
    }

    [Test("AC-PRE-06 AC-POST-04 DeterministicOrder_IsIndependentOfSubscriptionOrder_ForBothPhases")]
    public void DeterministicOrder_IsIndependentOfSubscriptionOrder_ForBothPhases()
    {
        (string[] Pre, string[] Post, DamageOutcome Outcome) Run(bool reversed)
        {
            var world = new FakeDamageWorld().Seed(VictimId, health: 100d, generation: 1, revision: 0);
            var bus = new EventBus();
            var pipeline = new DamagePipeline(bus, world);
            var preOrder = new List<string>();
            var postOrder = new List<string>();

            var preHandlers = new (string Name, string Plugin, long Generation, int Priority, SLForge.NextGen.Runtime.Events.EventHandler<BeforeDamageArgs> Handler)[]
            {
                ("pre-alpha", "alpha", 1, 5, _ => preOrder.Add("pre-alpha")),
                ("pre-beta", "beta", 1, 5, _ => preOrder.Add("pre-beta")),
                ("pre-gamma", "gamma", 1, 10, _ => preOrder.Add("pre-gamma")),
            };
            var postHandlers = new (string Name, string Plugin, long Generation, int Priority, SLForge.NextGen.Runtime.Events.EventHandler<AfterDamageArgs> Handler)[]
            {
                ("post-alpha", "alpha", 1, 1, _ => postOrder.Add("post-alpha")),
                ("post-beta", "beta", 1, 1, _ => postOrder.Add("post-beta")),
                ("post-gamma", "gamma", 1, 5, _ => postOrder.Add("post-gamma")),
            };

            IEnumerable<(string Name, string Plugin, long Generation, int Priority, SLForge.NextGen.Runtime.Events.EventHandler<BeforeDamageArgs> Handler)> preSequence =
                reversed ? Enumerable.Reverse(preHandlers) : preHandlers;
            foreach (var h in preSequence)
            {
                bus.SubscribeBeforeDamage(new EventOwner(h.Plugin, h.Generation), h.Handler, h.Priority, h.Name);
            }

            IEnumerable<(string Name, string Plugin, long Generation, int Priority, SLForge.NextGen.Runtime.Events.EventHandler<AfterDamageArgs> Handler)> postSequence =
                reversed ? Enumerable.Reverse(postHandlers) : postHandlers;
            foreach (var h in postSequence)
            {
                bus.SubscribeAfterDamage(new EventOwner(h.Plugin, h.Generation), h.Handler, h.Priority, h.Name);
            }

            var outcome = pipeline.ApplyDamage(Request());
            return (preOrder.ToArray(), postOrder.ToArray(), outcome.Value!);
        }

        var forward = Run(reversed: false);
        var reverse = Run(reversed: true);

        var expectedPre = new[] { "pre-gamma", "pre-alpha", "pre-beta" };
        var expectedPost = new[] { "post-gamma", "post-alpha", "post-beta" };

        Assert.SequenceEqual(expectedPre, forward.Pre, "priority desc, then plugin id ordinal asc");
        Assert.SequenceEqual(expectedPre, reverse.Pre, "the pre order is independent of load/subscription order");
        Assert.SequenceEqual(expectedPost, forward.Post, "the post order uses the same total order");
        Assert.SequenceEqual(expectedPost, reverse.Post, "the post order is independent of load/subscription order");
        Assert.SequenceEqual(expectedPre, forward.Outcome.BeforeHandlers.Select(h => h.HandlerName!), "the outcome matches the pre dispatch");
        Assert.SequenceEqual(expectedPost, forward.Outcome.AfterHandlers.Select(h => h.HandlerName!), "the outcome matches the post dispatch");
    }

    [Test("AC-PRE-04 AC-POST-03 DetachedSnapshot_HandlersNeverSeeOrMutateTheLiveRequestOrLaterSnapshots")]
    public void DetachedSnapshot_HandlersNeverSeeOrMutateTheLiveRequestOrLaterSnapshots()
    {
        var (world, bus, pipeline) = Create();
        var owner = new EventOwner("alpha", 1);
        BeforeDamageArgs? firstPreArgs = null;
        AfterDamageArgs? firstPostArgs = null;
        AfterDamageArgs? secondPostArgs = null;
        var firstPostApplied = -1d;
        long firstPostRevision = -1L;

        bus.SubscribeBeforeDamage(owner, args =>
        {
            // Only the first action is mutated. The second action's pre dispatch
            // must observe the new request's own 5d/"bleed" values so that its
            // distinct post snapshot is observable; an unconditional mutation
            // here would make both commits 33d/"cold" by design.
            if (firstPreArgs is null)
            {
                args.Amount = 33d;
                args.DamageType = "cold";
                firstPreArgs = args;
            }
        }, 0, "pre");
        bus.SubscribeAfterDamage(owner, args =>
        {
            if (firstPostArgs is null)
            {
                firstPostArgs = args;
                firstPostApplied = args.AppliedAmount;
                firstPostRevision = args.VictimRevision;
            }
            else
            {
                secondPostArgs = args;
            }
        }, 0, "post");

        var firstRequest = Request();
        var first = pipeline.ApplyDamage(firstRequest);
        var second = pipeline.ApplyDamage(Request(amount: 5d, damageType: "bleed", damageId: "dmg-test-2"));

        Assert.True(first.IsSuccess && second.IsSuccess, "both actions apply");
        Assert.Equal(25d, firstRequest.Amount, "the first request is still the original detached value");
        Assert.Equal("bullet", firstRequest.DamageType, "the first request's type is untouched");
        Assert.Equal(33d, first.Value!.AppliedAmount, "the first outcome preserves its own frozen applied amount");
        Assert.Equal("cold", first.Value.DamageType, "the first outcome preserves its own frozen type");
        Assert.Equal(33d, firstPostApplied, "the first post payload keeps the applied amount from its commit");
        Assert.Equal(1L, firstPostRevision, "the first post payload keeps its revision from its commit");
        Assert.NotNull(firstPreArgs, "the pre payload was captured");
        Assert.Equal(33d, firstPreArgs!.Amount, "a later dispatch did not mutate the earlier pre payload");
        Assert.Equal("cold", firstPreArgs.DamageType, "the earlier pre payload keeps its type");
        Assert.NotNull(firstPostArgs, "the first post payload was captured");
        Assert.NotNull(secondPostArgs, "the second post payload was captured");
        Assert.NotSame(firstPostArgs!, secondPostArgs!, "each post dispatch receives a distinct snapshot object");
        Assert.Equal(33d, firstPostArgs!.AppliedAmount, "the second commit did not rewrite the first committed snapshot");
        Assert.Equal(5d, secondPostArgs!.AppliedAmount, "the second post snapshot carries its own applied amount");
        Assert.Equal(62d, world.HealthOf(VictimId), "health reflects both independent commits");
        Assert.Equal(2, world.MutationCount, "two commits happened");
    }

    [Test("AC-PRE-05 CallbackDepth_ReentrantApplyDamage_IsBounded_AndTheRefusedCallCommitsNothing")]
    public void CallbackDepth_ReentrantApplyDamage_IsBounded_AndTheRefusedCallCommitsNothing()
    {
        var world = new FakeDamageWorld().Seed(VictimId, health: 1_000_000d, generation: 1, revision: 0);
        for (var i = 1; i <= EventBus.MaxDispatchDepth; i++)
        {
            // Each admitted nesting level commits against its own victim. A shared
            // victim would make every enclosing action's pinned admission revision
            // stale by the time its pre dispatch returns, so the outer action would
            // fail with RevisionMismatch instead of exercising the depth bound.
            world.Seed(new EntityId(1000 + i), health: 1_000_000d, generation: 1, revision: 0);
        }

        var bus = new EventBus();
        DamagePipeline? pipeline = null;
        var owner = new EventOwner("alpha", 1);
        var preCalls = 0;
        OperationOutcome<DamageOutcome>? deepestRejected = null;

        bus.SubscribeBeforeDamage(owner, _ =>
        {
            preCalls++;
            var nested = pipeline!.ApplyDamage(new DamageRequest
            {
                DamageId = $"dmg-reentrant-{preCalls}",
                Attacker = AttackerId,
                Victim = new EntityId(1000 + preCalls),
                VictimGeneration = 1,
                Amount = 1d,
                DamageType = "bullet",
            });
            if (nested.Status == OperationStatus.CallbackDepthExceeded)
            {
                deepestRejected = nested;
            }
        }, 0, "reentrant");
        pipeline = new DamagePipeline(bus, world);

        var outer = pipeline.ApplyDamage(Request(amount: 1d, damageId: "dmg-reentrant-outer"));

        Assert.True(outer.IsSuccess, "the outermost action still succeeds after the bounded recursion is refused");
        Assert.NotNull(deepestRejected, "the recursion was stopped by the dispatch-depth guard");
        Assert.Equal(OperationStatus.CallbackDepthExceeded, deepestRejected!.Status, "the refused nested call is typed");
        Assert.Equal(ErrorCode.CallbackDepthExceeded, deepestRejected.Error!.Code, "typed callback depth error");
        Assert.False(deepestRejected.Value!.Committed, "the refused nested call committed nothing");
        Assert.Equal(EventBus.MaxDispatchDepth, preCalls, "the handler ran once per admitted nesting level, bounded by the limit");
        Assert.Equal(EventBus.MaxDispatchDepth, world.MutationCount, "exactly the admitted nesting levels committed, none more");
        Assert.Equal(1_000_000d - 1d, world.HealthOf(VictimId), "the outer action committed exactly once");
        for (var i = 1; i < EventBus.MaxDispatchDepth; i++)
        {
            Assert.Equal(1_000_000d - 1d, world.HealthOf(new EntityId(1000 + i)), "each admitted nested level committed exactly once");
        }

        Assert.Equal(1_000_000d, world.HealthOf(new EntityId(1000 + EventBus.MaxDispatchDepth)), "the refused nested call's target was not mutated");
    }

    [Test("AC-POST-05 RoundEpoch_RequestForAnEndedRound_IsRejectedAsStale_NoPost")]
    public void RoundEpoch_RequestForAnEndedRound_IsRejectedAsStale_NoPost()
    {
        var world = new FakeDamageWorld().Seed(VictimId, health: 100d, generation: 1, revision: 0, roundEpoch: 2);
        var bus = new EventBus();
        var pipeline = new DamagePipeline(bus, world);
        var owner = new EventOwner("alpha", 1);
        var preCalls = 0;
        var postCalls = 0;
        bus.SubscribeBeforeDamage(owner, _ => preCalls++, 0, "pre");
        bus.SubscribeAfterDamage(owner, _ => postCalls++, 0, "post");

        var outcome = pipeline.ApplyDamage(Request(roundEpoch: 1));

        Assert.False(outcome.IsSuccess, "work captured for an ended round is stale");
        Assert.Equal(OperationStatus.Stale, outcome.Status, "stale round is typed as Stale");
        Assert.Equal(ErrorCode.Expired, outcome.Error!.Code, "the round precondition failed as Expired");
        Assert.False(outcome.Value!.Committed, "nothing committed");
        Assert.Equal(0, preCalls, "stale work never reaches plugin handlers");
        Assert.Equal(0, postCalls, "stale work raises no post event");
        Assert.Equal(0, world.ApplyAttempts, "no world commit attempt");
        Assert.Equal(100d, world.HealthOf(VictimId), "health is unchanged");
    }

    [Test("AC-POST-05 RoundEpoch_EndedBetweenAdmissionAndCommit_IsRejectedAndNotCommitted")]
    public void RoundEpoch_EndedBetweenAdmissionAndCommit_IsRejectedAndNotCommitted()
    {
        var world = new FakeDamageWorld().Seed(VictimId, health: 100d, generation: 1, revision: 0, roundEpoch: 4);
        var bus = new EventBus();
        var pipeline = new DamagePipeline(bus, world);
        var owner = new EventOwner("alpha", 1);
        var postCalls = 0;
        bus.SubscribeBeforeDamage(owner, _ => world.SetRoundEpoch(VictimId, 5), 0, "round-ender");
        bus.SubscribeAfterDamage(owner, _ => postCalls++, 0, "post");

        var outcome = pipeline.ApplyDamage(Request(roundEpoch: 4));

        Assert.False(outcome.IsSuccess, "a round change during dispatch invalidates the action");
        Assert.Equal(OperationStatus.Stale, outcome.Status, "round expiry is typed as Stale");
        Assert.Equal(ErrorCode.Expired, outcome.Error!.Code, "round precondition failed as Expired");
        Assert.Equal(0, world.ApplyAttempts, "the validator gate stopped the commit after the round moved");
        Assert.Equal(0, world.MutationCount, "no mutation occurred");
        Assert.Equal(0, postCalls, "no post event after the failed round validation");
        Assert.Equal(100d, world.HealthOf(VictimId), "health is unchanged");
    }

    [Test("AC-POST-05 RoundEpoch_AdvancedByPreHandler_WithNoCallerEpoch_IsRejectedAsStale_NoCommitNoPost")]
    public void RoundEpoch_AdvancedByPreHandler_WithNoCallerEpoch_IsRejectedAsStale_NoCommitNoPost()
    {
        // Regression for round-epoch pinning at admission: the caller omits
        // ExpectedRoundEpoch, so the pipeline must pin the epoch it observed at
        // admission (4) and validate the fresh read against that pinned value.
        var world = new FakeDamageWorld().Seed(VictimId, health: 100d, generation: 1, revision: 0, roundEpoch: 4);
        var bus = new EventBus();
        var pipeline = new DamagePipeline(bus, world);
        var owner = new EventOwner("alpha", 1);
        var preCalls = 0;
        var postCalls = 0;
        bus.SubscribeBeforeDamage(owner, _ =>
        {
            preCalls++;
            world.SetRoundEpoch(VictimId, 5);
        }, 0, "round-ender");
        bus.SubscribeAfterDamage(owner, _ => postCalls++, 0, "post");

        var outcome = pipeline.ApplyDamage(Request()); // ExpectedRoundEpoch == null

        Assert.False(outcome.IsSuccess, "a round change during dispatch invalidates an unpinned-epoch action");
        Assert.Equal(OperationStatus.Stale, outcome.Status, "round expiry is typed as Stale");
        Assert.Equal(ErrorCode.Expired, outcome.Error!.Code, "round precondition failed as Expired");
        Assert.Equal(1, preCalls, "the pre handler ran before the round moved");
        Assert.Equal(0, world.ApplyAttempts, "the validator gate stopped the commit after the round moved");
        Assert.Equal(0, world.MutationCount, "no mutation occurred");
        Assert.Equal(0, postCalls, "no post event after the failed round validation");
        Assert.Equal(5L, outcome.Value!.RoundEpoch, "the outcome reports the fresh epoch that invalidated the action");
        Assert.False(outcome.Value.Committed, "nothing was committed");
        Assert.Equal(100d, world.HealthOf(VictimId), "health is unchanged");
    }

    [Test("AC-PRE-06 AC-POST-01 CommandIdempotency_EndToEnd_ReplayDoesNotDamageTwice")]
    public void CommandIdempotency_EndToEnd_ReplayDoesNotDamageTwice()
    {
        var (world, bus, pipeline) = Create();
        var owner = new EventOwner("alpha", 1);
        var postCalls = 0;
        bus.SubscribeAfterDamage(owner, _ => postCalls++, 0, "post");

        var handlerCalls = 0;
        var processor = new CommandProcessor<DamageRequest, DamageOutcome>(
            envelope =>
            {
                handlerCalls++;
                var result = pipeline.ApplyDamage(envelope.Payload);
                return result.IsSuccess
                    ? OperationResult<DamageOutcome>.Success(result.Value!)
                    : OperationResult<DamageOutcome>.Failure(
                        result.Status,
                        result.Error ?? OperationError.FromStatus(result.Status));
            },
            new CommandProcessorOptions(generationId: "alpha#1", roundEpoch: 0, ownerThreadId: Environment.CurrentManagedThreadId));

        CommandEnvelope<DamageRequest> Command(string id, double amount) =>
            new(id, "alpha#1", 0, RevisionPrecondition.None, Request(amount: amount, damageId: "dmg-" + id));

        var first = processor.Process(Command("cmd-1", 25d));
        var replay = processor.Process(Command("cmd-1", 25d));

        Assert.True(first.IsSuccess, "the first command applies");
        Assert.Equal(25d, first.Value!.AppliedAmount, "first damage applied 25");
        Assert.Same(first, replay, "the replay returns the identical cached result");
        Assert.Equal(1, handlerCalls, "the pipeline was invoked once for the replayed command id");
        Assert.Equal(1, postCalls, "exactly one AfterDamage event for the replayed command");
        Assert.Equal(1, world.ApplyAttempts, "exactly one commit attempt for the replayed command");
        Assert.Equal(75d, world.HealthOf(VictimId), "the replay did not damage the victim a second time");

        var secondCommand = processor.Process(Command("cmd-2", 10d));
        Assert.True(secondCommand.IsSuccess, "a distinct command id applies");
        Assert.Equal(2, handlerCalls, "a distinct command id reaches the pipeline");
        Assert.Equal(2, postCalls, "a distinct command produces its own post event");
        Assert.Equal(65d, world.HealthOf(VictimId), "the second command applies exactly one additional hit");
    }
}
