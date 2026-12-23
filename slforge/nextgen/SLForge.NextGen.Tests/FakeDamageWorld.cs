using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Revisions;
using SLForge.NextGen.Runtime.Results;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Deterministic in-memory <see cref="IDamageWorld"/> used by the damage-slice tests.
/// It implements the documented atomic commit contract itself (generation, revision,
/// round-epoch and alive checks) rather than delegating to production code, so tests
/// that expect a rejection prove the pipeline's wire-up and the test's own world model
/// agree. Every call is counted and every commit request is retained for inspection.
/// </summary>
internal sealed class FakeDamageWorld : IDamageWorld
{
    private readonly Dictionary<long, EntityState> _entities = new();

    /// <summary>All commit requests the pipeline sent, including rejected ones.</summary>
    public List<DamageCommitRequest> CommitRequests { get; } = new();

    /// <summary>Number of <see cref="Read"/> calls.</summary>
    public int ReadCount { get; private set; }

    /// <summary>Number of <see cref="TryApplyDamage"/> calls.</summary>
    public int ApplyAttempts { get; private set; }

    /// <summary>Number of commits that actually changed entity state.</summary>
    public int MutationCount { get; private set; }

    /// <summary>
    /// Optional hook invoked at the start of <see cref="TryApplyDamage"/>, before the
    /// authoritative checks. Tests use it to simulate another writer landing between
    /// validation and commit, so the world's commit-time rejection path is exercised.
    /// </summary>
    public Action? BeforeApply { get; set; }

    public FakeDamageWorld Seed(
        EntityId id,
        double health = 100d,
        long generation = 1,
        long revision = 0,
        long roundEpoch = 0,
        bool alive = true)
    {
        _entities[id.Value] = new EntityState
        {
            Generation = generation,
            Revision = new Revision(revision),
            Health = health,
            IsAlive = alive,
            RoundEpoch = roundEpoch,
        };
        return this;
    }

    public DamageSnapshot? Read(EntityId id)
    {
        ReadCount++;
        return _entities.TryGetValue(id.Value, out var entity)
            ? new DamageSnapshot(id, entity.Generation, entity.Revision, entity.Health, entity.IsAlive, entity.RoundEpoch)
            : null;
    }

    public OperationResult<DamageCommit> TryApplyDamage(DamageCommitRequest request)
    {
        ArgumentNullException.ThrowIfNull(request);
        ApplyAttempts++;
        CommitRequests.Add(request);
        BeforeApply?.Invoke();

        if (!_entities.TryGetValue(request.Victim.Value, out var entity))
        {
            return OperationResult<DamageCommit>.Failure(
                OperationStatus.NotFound,
                OperationError.NotFound($"Victim {request.Victim.Value} does not exist."));
        }

        if (entity.Generation != request.VictimGeneration)
        {
            return OperationResult<DamageCommit>.Failure(
                OperationStatus.Stale,
                OperationError.Stale(
                    $"Victim {request.Victim.Value} generation {entity.Generation} does not match " +
                    $"request generation {request.VictimGeneration}."));
        }

        if (request.ExpectedRoundEpoch.HasValue && request.ExpectedRoundEpoch.Value != entity.RoundEpoch)
        {
            return OperationResult<DamageCommit>.Failure(
                OperationStatus.Expired,
                OperationError.Expired(
                    $"Victim {request.Victim.Value} is in round epoch {entity.RoundEpoch}, " +
                    $"not {request.ExpectedRoundEpoch.Value}."));
        }

        if (!entity.IsAlive)
        {
            return OperationResult<DamageCommit>.Failure(
                OperationStatus.Rejected,
                OperationError.Create(ErrorCode.Rejected, "The victim is not alive."));
        }

        if (entity.Revision != request.ExpectedRevision)
        {
            return OperationResult<DamageCommit>.Failure(
                OperationStatus.RevisionMismatch,
                OperationError.RevisionMismatch(request.ExpectedRevision, entity.Revision));
        }

        if (double.IsNaN(request.Amount) || double.IsInfinity(request.Amount) || request.Amount < 0d)
        {
            return OperationResult<DamageCommit>.Failure(
                OperationStatus.ValidationFailed,
                OperationError.ValidationFailed($"Amount {request.Amount} is not a finite non-negative number."));
        }

        var applied = Math.Min(request.Amount, entity.Health);
        entity.Health -= applied;
        entity.IsAlive = entity.Health > 0d;
        entity.Revision = entity.Revision.Next();
        MutationCount++;

        return OperationResult<DamageCommit>.Success(
            new DamageCommit(entity.Revision, !entity.IsAlive, applied));
    }

    /// <summary>Simulates another writer committing against the same entity between reads.</summary>
    public Revision BumpRevisionExternally(EntityId id)
    {
        var entity = Get(id);
        entity.Revision = entity.Revision.Next();
        MutationCount++;
        return entity.Revision;
    }

    /// <summary>Replaces the slot generation to simulate id reuse while a dispatch is in flight.</summary>
    public void SetGeneration(EntityId id, long generation) => Get(id).Generation = generation;

    /// <summary>
    /// Marks the entity dead without touching health or revision. The differential
    /// fixtures use this for the <c>killVictim</c> hook/action, which only flips the
    /// alive flag before the world's authoritative checks run.
    /// </summary>
    public void Kill(EntityId id) => Get(id).IsAlive = false;

    /// <summary>Moves the entity to a different round epoch without touching its health or revision.</summary>
    public void SetRoundEpoch(EntityId id, long roundEpoch) => Get(id).RoundEpoch = roundEpoch;

    public double HealthOf(EntityId id) => Get(id).Health;

    public Revision RevisionOf(EntityId id) => Get(id).Revision;

    public bool IsAlive(EntityId id) => Get(id).IsAlive;

    public long RoundEpochOf(EntityId id) => Get(id).RoundEpoch;

    public long GenerationOf(EntityId id) => Get(id).Generation;

    public bool Contains(EntityId id) => _entities.ContainsKey(id.Value);

    private EntityState Get(EntityId id) =>
        _entities.TryGetValue(id.Value, out var entity)
            ? entity
            : throw new InvalidOperationException($"Fake world has no entity {id.Value}.");

    private sealed class EntityState
    {
        public long Generation;
        public Revision Revision;
        public double Health;
        public bool IsAlive;
        public long RoundEpoch;
    }
}
