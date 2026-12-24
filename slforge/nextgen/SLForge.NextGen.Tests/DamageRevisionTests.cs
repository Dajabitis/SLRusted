using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Revisions;
using SLForge.NextGen.Runtime.Results;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Stale/reused-entity and revision-mismatch tests for the damage slice. The pipeline
/// has two gates (admission and a fresh read after pre-handlers) and the world has the
/// authoritative compare-and-apply; each gate is exercised separately so a rejection
/// never gets credit for the wrong layer. No rejection may commit, mutate health or
/// raise AfterDamage.
/// </summary>
public sealed class DamageRevisionTests
{
    private static readonly EntityId VictimId = new(42);
    private static readonly EntityId AttackerId = new(7);

    private static DamageRequest Request(
        long generation = 1,
        Revision? expectedRevision = null,
        double amount = 25d,
        string? damageId = "dmg-revision-1") =>
        new()
        {
            DamageId = damageId,
            Attacker = AttackerId,
            Victim = VictimId,
            VictimGeneration = generation,
            Amount = amount,
            DamageType = "bullet",
            ExpectedRevision = expectedRevision,
        };

    private static (FakeDamageWorld World, EventBus Bus, DamagePipeline Pipeline, int[] PostCalls) Create()
    {
        var world = new FakeDamageWorld().Seed(VictimId, health: 100d, generation: 1, revision: 0);
        var bus = new EventBus();
        var pipeline = new DamagePipeline(bus, world);
        return (world, bus, pipeline, new int[1]);
    }

    [Test("AC-POST-05 StaleEntity_ReusedGenerationAtAdmission_IsRejected_NoHandlersNoPostNoWrite")]
    public void StaleEntity_ReusedGenerationAtAdmission_IsRejected_NoHandlersNoPostNoWrite()
    {
        var (world, bus, pipeline, postCalls) = Create();
        world.Seed(VictimId, health: 100d, generation: 2, revision: 0);
        var owner = new EventOwner("alpha", 1);
        var preCalls = 0;
        bus.SubscribeBeforeDamage(owner, _ => preCalls++, 0, "pre");
        bus.SubscribeAfterDamage(owner, _ => postCalls[0]++, 0, "post");

        var outcome = pipeline.ApplyDamage(Request(generation: 1));

        Assert.False(outcome.IsSuccess, "damage for a previous generation is stale");
        Assert.Equal(OperationStatus.Stale, outcome.Status, "stale generation is typed as Stale");
        Assert.Equal(ErrorCode.StaleEntity, outcome.Error!.Code, "typed StaleEntity");
        Assert.False(outcome.Value!.Committed, "nothing committed");
        Assert.Equal(0, preCalls, "stale work never reaches plugin handlers");
        Assert.Equal(0, postCalls[0], "stale work raises no post event");
        Assert.Equal(0, world.ApplyAttempts, "no world commit attempt");
        Assert.Equal(100d, world.HealthOf(VictimId), "the reused slot's health is untouched");
    }

    [Test("AC-PRE-03 StaleEntity_SlotReusedDuringPreDispatch_IsRejectedByValidation_NoCommitNoPost")]
    public void StaleEntity_SlotReusedDuringPreDispatch_IsRejectedByValidation_NoCommitNoPost()
    {
        var (world, bus, pipeline, postCalls) = Create();
        var owner = new EventOwner("alpha", 1);
        var preCalls = 0;
        bus.SubscribeBeforeDamage(owner, _ =>
        {
            preCalls++;
            world.SetGeneration(VictimId, 2); // slot reused while handlers run
        }, 0, "reuser");
        bus.SubscribeAfterDamage(owner, _ => postCalls[0]++, 0, "post");

        var outcome = pipeline.ApplyDamage(Request(generation: 1));

        Assert.False(outcome.IsSuccess, "reuse during dispatch invalidates the action");
        Assert.Equal(OperationStatus.Stale, outcome.Status, "typed Stale");
        Assert.Equal(ErrorCode.StaleEntity, outcome.Error!.Code, "typed StaleEntity reported by validation");
        Assert.Equal(1, preCalls, "the pre handler ran; its changes were not committed");
        Assert.Equal(0, world.ApplyAttempts, "the validator gate stopped the commit");
        Assert.Equal(0, world.MutationCount, "no mutation");
        Assert.Equal(0, postCalls[0], "no post event after stale validation");
        Assert.Equal(100d, world.HealthOf(VictimId), "health is unchanged");
    }

    [Test("AC-POST-05 StaleEntity_ReusedAtCommit_WorldRejectsAuthoritatively_NoPost")]
    public void StaleEntity_ReusedAtCommit_WorldRejectsAuthoritatively_NoPost()
    {
        var (world, bus, pipeline, postCalls) = Create();
        var owner = new EventOwner("alpha", 1);
        bus.SubscribeAfterDamage(owner, _ => postCalls[0]++, 0, "post");
        world.BeforeApply = () => world.SetGeneration(VictimId, 2); // lands after validation, before commit

        var outcome = pipeline.ApplyDamage(Request(generation: 1));

        Assert.False(outcome.IsSuccess, "the world's commit-time generation check is authoritative");
        Assert.Equal(OperationStatus.Stale, outcome.Status, "typed Stale from the world result");
        Assert.Equal(ErrorCode.StaleEntity, outcome.Error!.Code, "typed StaleEntity");
        Assert.False(outcome.Value!.Committed, "nothing committed");
        Assert.Equal(1, world.ApplyAttempts, "the commit was attempted and rejected atomically");
        Assert.Equal(0, world.MutationCount, "no state mutation on rejection");
        Assert.Equal(0, postCalls[0], "no post event for a rejected commit");
        Assert.Equal(100d, world.HealthOf(VictimId), "health is unchanged");
    }

    [Test("AC-PRE-01 RevisionMismatch_ExplicitPrecondition_RejectedBeforeHandlers_NoPost")]
    public void RevisionMismatch_ExplicitPrecondition_RejectedBeforeHandlers_NoPost()
    {
        var (world, bus, pipeline, postCalls) = Create();
        world.Seed(VictimId, health: 100d, generation: 1, revision: 3);
        var owner = new EventOwner("alpha", 1);
        var preCalls = 0;
        bus.SubscribeBeforeDamage(owner, _ => preCalls++, 0, "pre");
        bus.SubscribeAfterDamage(owner, _ => postCalls[0]++, 0, "post");

        var outcome = pipeline.ApplyDamage(Request(expectedRevision: new Revision(2)));

        Assert.False(outcome.IsSuccess, "the stale revision precondition is rejected");
        Assert.Equal(OperationStatus.RevisionMismatch, outcome.Status, "typed RevisionMismatch");
        Assert.Equal(ErrorCode.RevisionMismatch, outcome.Error!.Code, "error code is RevisionMismatch");
        Assert.False(outcome.Value!.Committed, "nothing committed");
        Assert.Equal(0, preCalls, "a stale expected revision is refused before handlers run");
        Assert.Equal(0, postCalls[0], "no post event");
        Assert.Equal(0, world.ApplyAttempts, "no commit attempt");
        Assert.Equal(new Revision(3), world.RevisionOf(VictimId), "the world revision is unchanged");
        Assert.Equal(100d, world.HealthOf(VictimId), "health is unchanged");
    }

    [Test("RevisionMismatch_ConcurrentWriterDuringPreDispatch_IsRejectedBeforeWorldCall_NoPost")]
    public void RevisionMismatch_ConcurrentWriterDuringPreDispatch_IsRejectedBeforeWorldCall_NoPost()
    {
        var (world, bus, pipeline, postCalls) = Create();
        var owner = new EventOwner("alpha", 1);
        bus.SubscribeBeforeDamage(owner, _ => world.BumpRevisionExternally(VictimId), 0, "concurrent-writer");
        bus.SubscribeAfterDamage(owner, _ => postCalls[0]++, 0, "post");

        var outcome = pipeline.ApplyDamage(Request());

        Assert.False(outcome.IsSuccess, "a concurrent commit invalidates the in-flight action");
        Assert.Equal(OperationStatus.RevisionMismatch, outcome.Status, "typed RevisionMismatch");
        Assert.Equal(ErrorCode.RevisionMismatch, outcome.Error!.Code, "typed RevisionMismatch error");
        Assert.Equal(0, world.ApplyAttempts, "the post-handler validation gate stopped the commit");
        Assert.Equal(0, postCalls[0], "no post event");
        Assert.Equal(new Revision(1), world.RevisionOf(VictimId), "only the concurrent writer advanced the revision");
        Assert.Equal(100d, world.HealthOf(VictimId), "the contested damage was not applied");
    }

    [Test("RevisionMismatch_ExternalWriterJustBeforeCommit_WorldRejectsAuthoritatively_NoPost")]
    public void RevisionMismatch_ExternalWriterJustBeforeCommit_WorldRejectsAuthoritatively_NoPost()
    {
        var (world, bus, pipeline, postCalls) = Create();
        var owner = new EventOwner("alpha", 1);
        bus.SubscribeAfterDamage(owner, _ => postCalls[0]++, 0, "post");
        world.BeforeApply = () => world.BumpRevisionExternally(VictimId);

        var outcome = pipeline.ApplyDamage(Request());

        Assert.False(outcome.IsSuccess, "the world's compare-and-apply rejects the now-stale revision");
        Assert.Equal(OperationStatus.RevisionMismatch, outcome.Status, "typed RevisionMismatch from the world result");
        Assert.Equal(ErrorCode.RevisionMismatch, outcome.Error!.Code, "typed RevisionMismatch error");
        Assert.Equal(1, world.ApplyAttempts, "the commit was attempted and rejected atomically");
        Assert.Equal(0, postCalls[0], "no post event for a rejected commit");
        Assert.Equal(new Revision(1), world.RevisionOf(VictimId), "the revision advanced only by the external writer");
        Assert.Equal(100d, world.HealthOf(VictimId), "the damage was not applied");
    }

    [Test("AC-PRE-03 NotFound_UnknownVictim_IsRejectedAtAdmission_NoHandlersNoPost")]
    public void NotFound_UnknownVictim_IsRejectedAtAdmission_NoHandlersNoPost()
    {
        var (world, bus, pipeline, postCalls) = Create();
        var owner = new EventOwner("alpha", 1);
        var preCalls = 0;
        bus.SubscribeBeforeDamage(owner, _ => preCalls++, 0, "pre");
        bus.SubscribeAfterDamage(owner, _ => postCalls[0]++, 0, "post");
        var unknown = new EntityId(999);

        var outcome = pipeline.ApplyDamage(new DamageRequest
        {
            DamageId = "dmg-missing",
            Attacker = AttackerId,
            Victim = unknown,
            VictimGeneration = 1,
            Amount = 10d,
            DamageType = "bullet",
        });

        Assert.False(outcome.IsSuccess, "damage to an unknown victim is rejected");
        Assert.Equal(OperationStatus.NotFound, outcome.Status, "typed NotFound");
        Assert.Equal(ErrorCode.EntityNotFound, outcome.Error!.Code, "typed EntityNotFound");
        Assert.Equal(0, preCalls, "no handler runs for a non-existent victim");
        Assert.Equal(0, postCalls[0], "no post event");
        Assert.Equal(0, world.ApplyAttempts, "no world commit attempt");
        Assert.False(world.Contains(unknown), "the world did not create the entity");
    }

    [Test("AC-PRE-03 VictimDead_IsRejectedAtAdmission_NoHandlersNoPostNoWrite")]
    public void VictimDead_IsRejectedAtAdmission_NoHandlersNoPostNoWrite()
    {
        var (world, bus, pipeline, postCalls) = Create();
        world.Seed(VictimId, health: 0d, generation: 1, revision: 0, alive: false);
        var owner = new EventOwner("alpha", 1);
        var preCalls = 0;
        bus.SubscribeBeforeDamage(owner, _ => preCalls++, 0, "pre");
        bus.SubscribeAfterDamage(owner, _ => postCalls[0]++, 0, "post");

        var outcome = pipeline.ApplyDamage(Request());

        Assert.False(outcome.IsSuccess, "a dead victim cannot be damaged again");
        Assert.Equal(OperationStatus.Rejected, outcome.Status, "typed Rejected");
        Assert.Equal(ErrorCode.Rejected, outcome.Error!.Code, "typed Rejected error");
        Assert.Equal(0, preCalls, "no handler for a dead victim");
        Assert.Equal(0, postCalls[0], "no post event");
        Assert.Equal(0, world.ApplyAttempts, "no commit attempt");
        Assert.Equal(0d, world.HealthOf(VictimId), "health stays at zero");
        Assert.False(world.IsAlive(VictimId), "the victim stays dead");
    }

    [Test("ZeroAmount_IsValid_CommitsRevisionedNoOp_AndRaisesPost")]
    public void ZeroAmount_IsValid_CommitsRevisionedNoOp_AndRaisesPost()
    {
        var (world, bus, pipeline, postCalls) = Create();
        var owner = new EventOwner("alpha", 1);
        double postApplied = -1d;
        bus.SubscribeAfterDamage(owner, args =>
        {
            postCalls[0]++;
            postApplied = args.AppliedAmount;
        }, 0, "post");

        var outcome = pipeline.ApplyDamage(Request(amount: 0d));

        Assert.True(outcome.IsSuccess, "zero damage is a valid revisioned no-op commit");
        Assert.Equal(0d, outcome.Value!.AppliedAmount, "zero was applied");
        Assert.True(outcome.Value.Committed, "the no-op still commits and advances the revision");
        Assert.Equal(new Revision(1), world.RevisionOf(VictimId), "the revision advanced once");
        Assert.Equal(100d, world.HealthOf(VictimId), "health is unchanged");
        Assert.Equal(1, postCalls[0], "a committed zero-damage action still raises one post event");
        Assert.Equal(0d, postApplied, "the post event reports zero applied damage");
    }
}
