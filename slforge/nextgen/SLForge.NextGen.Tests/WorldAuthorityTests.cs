using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Revisions;
using SLForge.NextGen.Runtime.Results;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Real-semantics audit for the world boundary. <see cref="FakeDamageWorld"/> models
/// the documented <see cref="IDamageWorld"/> contract on its own, so the existing
/// pipeline tests prove wire-up against an independent model, not against the game.
/// These tests pin two stronger properties: the pipeline must report the world's
/// authoritative commit result verbatim (not recompute it from the request), and a
/// lethal overkill must keep the world's clamp/death authoritative.
/// </summary>
public sealed class WorldAuthorityTests
{
    private static readonly EntityId Victim = new(42);
    private static readonly EntityId Attacker = new(7);

    [Test("WorldAuthoritative_CommitResult_IsReportedVerbatim_NotRecomputedFromRequest")]
    public void WorldAuthoritative_CommitResult_IsReportedVerbatim_NotRecomputedFromRequest()
    {
        // The scripted world deliberately returns values that differ from the
        // request (amount 999 proposed, 33.5 applied; revision 7 read, 42 committed;
        // killed true). A pipeline that recomputed any of these would fail here.
        var world = new ScriptedWorld();
        var bus = new EventBus();
        var pipeline = new DamagePipeline(bus, world);
        var owner = new EventOwner("alpha", 1);
        var post = new List<AfterDamageArgs>();
        bus.SubscribeAfterDamage(owner, (_, args) => post.Add(args), 0, "capture");

        var outcome = pipeline.ApplyDamage(new DamageRequest
        {
            DamageId = "dmg-authority",
            Attacker = Attacker,
            Victim = Victim,
            VictimGeneration = 1,
            Amount = 999d,
            DamageType = "rail",
            ExpectedRevision = new Revision(7),
            ExpectedRoundEpoch = 2,
        });

        Assert.True(outcome.IsSuccess, "the world's success is accepted");
        var value = outcome.Value!;
        Assert.Equal(999d, world.LastRequest!.Amount, "the pipeline forwards the proposal; it does not pre-clamp");
        Assert.Equal(33.5d, value.AppliedAmount, "the applied amount comes from the world's commit, not from the request");
        Assert.True(value.Killed, "the world's killed flag is reported verbatim");
        Assert.Equal(42L, value.Revision.Value, "the committed revision is the world's, not Read+1");
        Assert.Equal(1, post.Count, "the post event is raised once after the authoritative commit");
        Assert.Equal(33.5d, post[0].AppliedAmount, "AfterDamage carries the applied amount from the commit");
        Assert.True(post[0].Killed, "AfterDamage carries the world's killed flag");
        Assert.Equal(42L, post[0].Revision, "AfterDamage carries the committed revision");
    }

    [Test("LethalOverkill_UsesWorldClamp_AndRaisesPostOnce_ThenDeadVictimCannotBeHitAgain")]
    public void LethalOverkill_UsesWorldClamp_AndRaisesPostOnce_ThenDeadVictimCannotBeHitAgain()
    {
        var world = new FakeDamageWorld().Seed(Victim, health: 30d, generation: 1);
        var bus = new EventBus();
        var pipeline = new DamagePipeline(bus, world);
        var owner = new EventOwner("alpha", 1);
        var post = new List<AfterDamageArgs>();
        bus.SubscribeAfterDamage(owner, (_, args) => post.Add(args), 0, "capture");

        var outcome = pipeline.ApplyDamage(new DamageRequest
        {
            DamageId = "dmg-lethal",
            Attacker = Attacker,
            Victim = Victim,
            VictimGeneration = 1,
            Amount = 100d,
            DamageType = "explosion",
        });

        Assert.True(outcome.IsSuccess, "a lethal hit commits");
        var hit = outcome.Value!;
        Assert.Equal(100d, world.CommitRequests[0].Amount, "the world receives the full proposed amount");
        Assert.Equal(30d, hit.AppliedAmount, "the applied amount is clamped to remaining health by the world");
        Assert.True(hit.Killed, "the victim is reported killed");
        Assert.Equal(0d, world.HealthOf(Victim), "the world's health reaches zero");
        Assert.False(world.IsAlive(Victim), "the world marks the victim dead");
        Assert.Equal(1L, world.RevisionOf(Victim).Value, "the lethal commit advances the revision exactly once");
        Assert.Equal(1, world.MutationCount, "the world mutated once");
        Assert.Equal(1, post.Count, "one AfterDamage event for the lethal commit");
        Assert.Equal(30d, post[0].AppliedAmount, "the post payload reports the clamped amount");
        Assert.True(post[0].Killed, "the post payload reports death");

        var second = pipeline.ApplyDamage(new DamageRequest
        {
            DamageId = "dmg-after-death",
            Attacker = Attacker,
            Victim = Victim,
            VictimGeneration = 1,
            Amount = 10d,
            DamageType = "explosion",
        });

        Assert.False(second.IsSuccess, "a dead victim cannot be damaged again");
        Assert.Equal(OperationStatus.Rejected, second.Status, "the second hit is rejected as dead");
        Assert.Equal(1, world.MutationCount, "the rejected hit did not mutate the world");
        Assert.Equal(1, post.Count, "no second AfterDamage event");
        Assert.Equal(0d, world.HealthOf(Victim), "health stays at zero");
    }

    /// <summary>
    /// Deliberately non-realistic values, used only to prove that the pipeline
    /// trusts the world's commit result. It is not a model of the game.
    /// </summary>
    private sealed class ScriptedWorld : IDamageWorld
    {
        public int ApplyCalls { get; private set; }

        public DamageCommitRequest? LastRequest { get; private set; }

        public DamageSnapshot? Read(EntityId id) =>
            new(id, generation: 1, new Revision(7), health: 100d, isAlive: true, roundEpoch: 2);

        public OperationResult<DamageCommit> TryApplyDamage(DamageCommitRequest request)
        {
            ApplyCalls++;
            LastRequest = request;
            return OperationResult<DamageCommit>.Success(new DamageCommit(new Revision(42), killed: true, appliedAmount: 33.5d));
        }
    }
}
