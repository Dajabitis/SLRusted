using System.Threading;
using SLForge.NextGen.Runtime.Commands;
using SLForge.NextGen.Runtime.Revisions;
using SLForge.NextGen.Runtime.Results;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Command-processor idempotency tests. A damage command is represented by a small
/// payload; the handler stands in for the damage commit. These tests prove the
/// replay contract (the same command id never executes twice while its generation
/// and round remain current), generation/round rollover, stale-round rejection,
/// and the owner-thread check. The end-to-end processor + damage-pipeline test
/// lives in <see cref="DamagePipelineTests"/>.
/// </summary>
public sealed class CommandIdempotencyTests
{
    private sealed record DamageCommand(long Victim, double Amount, string DamageType);

    private static CommandEnvelope<DamageCommand> Command(
        string id = "cmd-damage-1",
        string generation = "alpha#1",
        long round = 0,
        DamageCommand? payload = null) =>
        new(id, generation, round, RevisionPrecondition.None,
            payload ?? new DamageCommand(100, 25d, "bullet"));

    [Test("AC-PRE-06 CommandIdempotency_ReplayOfSameCommandId_HandlerRunsOnce_ReturnsCachedResult")]
    public void CommandIdempotency_ReplayOfSameCommandId_HandlerRunsOnce_ReturnsCachedResult()
    {
        var handlerCalls = 0;
        var processor = new CommandProcessor<DamageCommand, int>(
            _ => OperationResult<int>.Success(++handlerCalls),
            new CommandProcessorOptions(generationId: "alpha#1", roundEpoch: 0));

        var first = processor.Process(Command());
        var second = processor.Process(Command());
        var third = processor.Process(Command());

        Assert.Equal(OperationStatus.Applied, first.Status, "first processing applies");
        Assert.Equal(1, first.Value, "handler result is carried");
        Assert.Equal(OperationStatus.Applied, second.Status, "replay returns the cached applied result");
        Assert.Equal(1, second.Value, "replay carries the original result value");
        Assert.Same(first, second, "replay returns the cached result instance unchanged");
        Assert.Same(first, third, "every replay returns the same cached result");
        Assert.Equal(1, handlerCalls, "the handler executed exactly once for the command id");
        Assert.Equal(1, processor.CachedCount, "the result is cached under its (generation, command id) key");
    }

    [Test("AC-PRE-06 CommandIdempotency_DistinctCommandIds_ApplySeparately")]
    public void CommandIdempotency_DistinctCommandIds_ApplySeparately()
    {
        var handlerCalls = 0;
        var processor = new CommandProcessor<DamageCommand, int>(
            _ => OperationResult<int>.Success(++handlerCalls),
            new CommandProcessorOptions(generationId: "alpha#1", roundEpoch: 0));

        var first = processor.Process(Command("cmd-damage-1"));
        var second = processor.Process(Command("cmd-damage-2", payload: new DamageCommand(100, 10d, "bullet")));

        Assert.Equal(1, first.Value, "first command result");
        Assert.Equal(2, second.Value, "second command executes its own handler call");
        Assert.Equal(2, handlerCalls, "two distinct command ids execute twice");
        Assert.Equal(2, processor.CachedCount, "both results are cached");
    }

    [Test("CommandIdempotency_HandlerFault_IsCached_AndNeverSilentlyReapplied")]
    public void CommandIdempotency_HandlerFault_IsCached_AndNeverSilentlyReapplied()
    {
        var handlerCalls = 0;
        var processor = new CommandProcessor<DamageCommand, int>(
            _ =>
            {
                handlerCalls++;
                throw new InvalidOperationException("commit failed");
            },
            new CommandProcessorOptions(generationId: "alpha#1", roundEpoch: 0));

        var first = processor.Process(Command());
        var replay = processor.Process(Command());

        Assert.Equal(OperationStatus.Rejected, first.Status, "a throwing handler becomes a typed rejection");
        Assert.Equal(ErrorCode.HandlerFault, first.Error!.Code, "the fault is typed as HandlerFault");
        Assert.Equal(1, handlerCalls, "the first call reached the handler");
        Assert.Same(first, replay, "the fault result is cached and returned on replay");
        Assert.Equal(1, handlerCalls, "an uncertain failed command is not silently re-applied");
    }

    [Test("CommandIdempotency_NewGeneration_PurgesCacheAndRerunsSameCommandId")]
    public void CommandIdempotency_NewGeneration_PurgesCacheAndRerunsSameCommandId()
    {
        var handlerCalls = 0;
        var processor = new CommandProcessor<DamageCommand, int>(
            _ => OperationResult<int>.Success(++handlerCalls),
            new CommandProcessorOptions(generationId: "alpha#1", roundEpoch: 0));

        Assert.Equal(1, processor.Process(Command(generation: "alpha#1")).Value, "first generation applies");

        processor.BeginGeneration("alpha#2", 0);

        var oldGeneration = processor.Process(Command(generation: "alpha#1"));
        Assert.Equal(OperationStatus.Expired, oldGeneration.Status,
            "a command from the retired generation is expired, not replayed");
        Assert.Equal(ErrorCode.GenerationMismatch, oldGeneration.Error!.Code, "typed generation mismatch");
        Assert.Equal(1, handlerCalls, "the expired-generation command never reaches the handler");

        var newGeneration = processor.Process(Command(generation: "alpha#2"));
        Assert.Equal(OperationStatus.Applied, newGeneration.Status, "the same command id in the new generation applies");
        Assert.Equal(2, newGeneration.Value, "the cache was purged, so the handler ran again");
        Assert.Equal(2, handlerCalls, "the new generation executes the command id exactly once");
    }

    [Test("AC-POST-05 CommandProcessor_StaleRound_IsRejectedWithoutHandlerInvocation")]
    public void CommandProcessor_StaleRound_IsRejectedWithoutHandlerInvocation()
    {
        var handlerCalls = 0;
        var processor = new CommandProcessor<DamageCommand, int>(
            _ => OperationResult<int>.Success(++handlerCalls),
            new CommandProcessorOptions(generationId: "alpha#1", roundEpoch: 1));

        var staleRound = processor.Process(Command(round: 0));
        Assert.Equal(OperationStatus.Expired, staleRound.Status, "a command from an ended round is expired");
        Assert.Equal(ErrorCode.RoundMismatch, staleRound.Error!.Code, "typed round mismatch");
        Assert.Equal(0, handlerCalls, "stale-round work never reaches the handler");

        Assert.Equal(1, processor.Process(Command(round: 1)).Value, "the current round applies");

        processor.AdvanceRound(2);
        var oldAfterAdvance = processor.Process(Command(id: "cmd-damage-2", round: 1));
        Assert.Equal(OperationStatus.Expired, oldAfterAdvance.Status, "work captured for the old round expires");
        Assert.Equal(ErrorCode.RoundMismatch, oldAfterAdvance.Error!.Code, "typed round mismatch after advance");
        Assert.Equal(1, handlerCalls, "the old-round command was not handled as a duplicate or as a new command");

        var current = processor.Process(Command(id: "cmd-damage-3", round: 2));
        Assert.Equal(OperationStatus.Applied, current.Status, "current-round command applies");
        Assert.Equal(2, handlerCalls, "handler runs for the current round");
    }

    [Test("CommandIdempotency_AdvanceRound_SameCommandIdExecutesAgainInNewRound")]
    public void CommandIdempotency_AdvanceRound_SameCommandIdExecutesAgainInNewRound()
    {
        var handlerCalls = 0;
        var processor = new CommandProcessor<DamageCommand, int>(
            _ => OperationResult<int>.Success(++handlerCalls),
            new CommandProcessorOptions(generationId: "alpha#1", roundEpoch: 0));

        var firstRound = processor.Process(Command());
        Assert.Equal(OperationStatus.Applied, firstRound.Status, "the first round applies");
        Assert.Equal(1, firstRound.Value, "the first handler result is carried");
        Assert.Equal(1, handlerCalls, "the handler ran once in the first round");

        processor.AdvanceRound(1);
        Assert.Equal(0, processor.CachedCount, "advancing the round purges the old-round cache");

        var oldRound = processor.Process(Command());
        Assert.Equal(OperationStatus.Expired, oldRound.Status, "a retry for the old round is expired");
        Assert.Equal(ErrorCode.RoundMismatch, oldRound.Error!.Code,
            "a late old-round command is rejected before the cache");
        Assert.Equal(1, handlerCalls, "the old-round retry never reaches the handler");

        var secondRound = processor.Process(Command(round: 1));
        Assert.Equal(OperationStatus.Applied, secondRound.Status, "the same command id applies in the new round");
        Assert.Equal(2, secondRound.Value, "the handler executed again in the new round");
        Assert.NotEqual(firstRound.Value, secondRound.Value, "the new-round result is not the old cached result");
        Assert.Equal(2, handlerCalls, "the handler executed once in each round");
        Assert.Equal(1, processor.CachedCount, "only the new-round result is cached");
    }

    [Test("CommandIdempotency_BeginGenerationSameGenerationNewRound_SameCommandIdExecutesAgain")]
    public void CommandIdempotency_BeginGenerationSameGenerationNewRound_SameCommandIdExecutesAgain()
    {
        var handlerCalls = 0;
        var processor = new CommandProcessor<DamageCommand, int>(
            _ => OperationResult<int>.Success(++handlerCalls),
            new CommandProcessorOptions(generationId: "alpha#1", roundEpoch: 0));

        var firstRound = processor.Process(Command());
        Assert.Equal(OperationStatus.Applied, firstRound.Status, "the first round applies");
        Assert.Equal(1, firstRound.Value, "the first handler result is carried");
        Assert.Equal(1, handlerCalls, "the handler ran once in the first round");

        processor.BeginGeneration("alpha#1", 1);
        Assert.Equal(0, processor.CachedCount, "a new round on the same generation purges the cache");

        var secondRound = processor.Process(Command(round: 1));
        Assert.Equal(OperationStatus.Applied, secondRound.Status, "the same command id applies in the new round");
        Assert.Equal(2, secondRound.Value, "the handler executed again in the new round");
        Assert.NotEqual(firstRound.Value, secondRound.Value, "the new-round result is not the old cached result");
        Assert.Equal(2, handlerCalls, "the handler executed once in each round");
        Assert.Equal(1, processor.CachedCount, "only the new-round result is cached");
    }

    [Test("CommandIdempotency_BeginGenerationSameGenerationAndRound_PreservesCache")]
    public void CommandIdempotency_BeginGenerationSameGenerationAndRound_PreservesCache()
    {
        var handlerCalls = 0;
        var processor = new CommandProcessor<DamageCommand, int>(
            _ => OperationResult<int>.Success(++handlerCalls),
            new CommandProcessorOptions(generationId: "alpha#1", roundEpoch: 0));

        var first = processor.Process(Command());
        Assert.Equal(1, first.Value, "the command applies in the first round");

        processor.BeginGeneration("alpha#1", 0);
        Assert.Equal(1, processor.CachedCount, "the same generation and round preserve the cache");

        var replay = processor.Process(Command());
        Assert.Same(first, replay, "the repeated generation and round returns the cached result unchanged");
        Assert.Equal(1, handlerCalls, "the handler did not execute again for the retained cache entry");
    }

    [Test("CommandIdempotency_ReentrantSameCommand_RejectsInFlightReplayWithoutReapplying")]
    public void CommandIdempotency_ReentrantSameCommand_RejectsInFlightReplayWithoutReapplying()
    {
        var handlerCalls = 0;
        OperationResult<int>? nested = null;
        CommandProcessor<DamageCommand, int>? processor = null;
        processor = new CommandProcessor<DamageCommand, int>(
            command =>
            {
                var ordinal = ++handlerCalls;
                if (ordinal == 1)
                {
                    nested = processor!.Process(command);
                }
                return OperationResult<int>.Success(ordinal);
            },
            new CommandProcessorOptions(generationId: "alpha#1", roundEpoch: 0));

        var first = processor.Process(Command());
        Assert.NotNull(nested, "the admitted handler attempted the nested replay");
        Assert.Equal(OperationStatus.Rejected, nested!.Status, "an in-flight result cannot yet be replayed");
        Assert.Equal(ErrorCode.Rejected, nested!.Error!.Code, "the pending replay has a typed rejection");
        Assert.False(nested!.HasValue, "the rejection does not fabricate a completed result");
        Assert.Equal(1, handlerCalls, "the same id cannot reenter its own handler");
        Assert.Equal(1, first.Value, "the original handler result is authoritative");
        Assert.Same(first, processor.Process(Command()), "subsequent replay returns the original completed result");
        Assert.Equal(1, processor.CachedCount, "only the completed result is cached");
    }

    [Test("CommandIdempotency_RoundAdvanceDuringHandler_DoesNotCacheExpiredResult")]
    public void CommandIdempotency_RoundAdvanceDuringHandler_DoesNotCacheExpiredResult()
    {
        var handlerCalls = 0;
        CommandProcessor<DamageCommand, int>? processor = null;
        processor = new CommandProcessor<DamageCommand, int>(
            command =>
            {
                var ordinal = ++handlerCalls;
                if (command.RoundEpoch == 0)
                {
                    processor!.AdvanceRound(1);
                }
                return OperationResult<int>.Success(ordinal);
            },
            new CommandProcessorOptions(generationId: "alpha#1", roundEpoch: 0));

        var old = processor.Process(Command());
        Assert.Equal(1, old.Value, "the admitted original invocation returns its actual result");
        Assert.Equal(0, processor.CachedCount, "a completion from the retired round does not repopulate the current cache");
        Assert.False(processor.TryGetResult("alpha#1", "cmd-damage-1", out _), "the old result is not addressable from the new round");
        var current = processor.Process(Command(round: 1));
        Assert.Equal(2, current.Value, "the same command id is admitted independently in the current round");
        Assert.Equal(2, handlerCalls, "each round dispatched exactly once");
        Assert.Same(current, processor.Process(Command(round: 1)), "the current result is cached");
    }

    [Test("CommandIdempotency_RoundAdvanceWithNestedNewRound_AllowsNewScopeAndRetainsCurrentResult")]
    public void CommandIdempotency_RoundAdvanceWithNestedNewRound_AllowsNewScopeAndRetainsCurrentResult()
    {
        var handlerCalls = 0;
        OperationResult<int>? nested = null;
        CommandProcessor<DamageCommand, int>? processor = null;
        processor = new CommandProcessor<DamageCommand, int>(
            command =>
            {
                var ordinal = ++handlerCalls;
                if (command.RoundEpoch == 0)
                {
                    processor!.AdvanceRound(1);
                    nested = processor!.Process(Command(round: 1));
                }
                return OperationResult<int>.Success(ordinal);
            },
            new CommandProcessorOptions(generationId: "alpha#1", roundEpoch: 0));

        var old = processor.Process(Command());
        Assert.Equal(1, old.Value, "the outer invocation retains its own result");
        Assert.NotNull(nested, "the admitted handler attempted a command in the new round");
        Assert.Equal(2, nested!.Value, "new round is a distinct scope even while the old handler returns");
        Assert.Equal(2, handlerCalls, "one dispatch per scope");
        Assert.Same(nested!, processor.Process(Command(round: 1)), "old completion cannot replace the new-round result");
        Assert.Equal(1, processor.CachedCount, "only the current-round result remains");
    }

    [Test("CommandIdempotency_GenerationChangeDuringHandler_DoesNotCacheRetiredResult")]
    public void CommandIdempotency_GenerationChangeDuringHandler_DoesNotCacheRetiredResult()
    {
        var handlerCalls = 0;
        CommandProcessor<DamageCommand, int>? processor = null;
        processor = new CommandProcessor<DamageCommand, int>(
            command =>
            {
                var ordinal = ++handlerCalls;
                if (command.GenerationId == "alpha#1")
                {
                    processor!.BeginGeneration("alpha#2", 0);
                }
                return OperationResult<int>.Success(ordinal);
            },
            new CommandProcessorOptions(generationId: "alpha#1", roundEpoch: 0));

        var old = processor.Process(Command());
        Assert.Equal(1, old.Value, "the admitted original invocation returns its actual result");
        Assert.Equal(0, processor.CachedCount, "the retired generation cannot reintroduce a stale cache entry");
        Assert.False(processor.TryGetResult("alpha#1", "cmd-damage-1", out _), "the retired result is not addressable");
        var current = processor.Process(Command(generation: "alpha#2"));
        Assert.Equal(2, current.Value, "the same id belongs independently to the new generation");
        Assert.Equal(2, handlerCalls, "the old and new generations each dispatch exactly once");
        Assert.Same(current, processor.Process(Command(generation: "alpha#2")), "the current result is cached");
    }

    [Test("CommandIdempotency_ReentrantOriginalFailureOrFault_RemainsCached")]
    public void CommandIdempotency_ReentrantOriginalFailureOrFault_RemainsCached()
    {
        foreach (bool throws in new[] { false, true })
        {
            var handlerCalls = 0;
            OperationResult<int>? nested = null;
            CommandProcessor<DamageCommand, int>? processor = null;
            processor = new CommandProcessor<DamageCommand, int>(
                command =>
                {
                    if (++handlerCalls == 1)
                    {
                        nested = processor!.Process(command);
                        if (throws)
                        {
                            throw new InvalidOperationException("original handler fault");
                        }
                        return OperationResult<int>.Failure(OperationStatus.Rejected,
                            OperationError.Create(ErrorCode.Rejected, "original handler rejection"));
                    }
                    return OperationResult<int>.Success(999);
                },
                new CommandProcessorOptions(generationId: "alpha#1", roundEpoch: 0));

            var original = processor.Process(Command());
            Assert.Equal(OperationStatus.Rejected, original.Status, "the admitted failure remains authoritative");
            Assert.Equal(throws ? ErrorCode.HandlerFault : ErrorCode.Rejected, original.Error!.Code,
                "original failure type is preserved");
            Assert.NotNull(nested, "the handler attempted a nested replay before completing");
            Assert.Equal(OperationStatus.Rejected, nested!.Status, "the temporary rejection is not an applied result");
            Assert.Equal(ErrorCode.Rejected, nested!.Error!.Code, "the in-flight replay has a typed rejection");
            Assert.False(ReferenceEquals(original, nested), "the in-flight rejection is not the final result");
            Assert.Equal(1, handlerCalls, "the original handler ran only once");
            Assert.Same(original, processor.Process(Command()), "replay returns the original failure, not the temporary rejection");
            Assert.Equal(1, processor.CachedCount, "only the final failure is cached");
        }
    }

    [Test("CommandIdempotency_GenerationReturnsToEqualIdentity_RetiredCompletionStillNotCached")]
    public void CommandIdempotency_GenerationReturnsToEqualIdentity_RetiredCompletionStillNotCached()
    {
        var handlerCalls = 0;
        CommandProcessor<DamageCommand, int>? processor = null;
        processor = new CommandProcessor<DamageCommand, int>(
            _ =>
            {
                var ordinal = ++handlerCalls;
                if (ordinal == 1)
                {
                    processor!.BeginGeneration("alpha#2", 0);
                    processor!.BeginGeneration("alpha#1", 0);
                }
                return OperationResult<int>.Success(ordinal);
            },
            new CommandProcessorOptions(generationId: "alpha#1", roundEpoch: 0));

        var retired = processor.Process(Command());
        Assert.Equal(1, retired.Value, "the original caller receives the actual result");
        Assert.Equal("alpha#1", processor.CurrentGenerationId, "A to B to A returns to an equal generation string");
        Assert.Equal(0L, processor.CurrentRoundEpoch!.Value, "the scope also has an equal round number");
        Assert.Equal(0, processor.CachedCount, "equal scope values cannot revive the retired invocation's cache admission");
        var current = processor.Process(Command());
        Assert.Equal(2, current.Value, "the newly admitted scope executes independently");
        Assert.Equal(2, handlerCalls, "the original scope and replacement scope each dispatch once");
        Assert.Same(current, processor.Process(Command()), "replacement result is cached");
    }

    [Test("AC-PRE-01 CommandProcessor_OffOwnerThread_IsTypedRejection_HandlerNotInvoked")]
    public void CommandProcessor_OffOwnerThread_IsTypedRejection_HandlerNotInvoked()
    {
        var handlerCalls = 0;
        var processor = new CommandProcessor<DamageCommand, int>(
            _ => OperationResult<int>.Success(++handlerCalls),
            new CommandProcessorOptions(
                generationId: "alpha#1",
                roundEpoch: 0,
                ownerThreadId: Environment.CurrentManagedThreadId));

        OperationResult<int>? observed = null;
        var thread = new Thread(() => observed = processor.Process(Command()));
        thread.Start();
        thread.Join();

        Assert.NotNull(observed, "the foreign thread observed a result rather than a crash");
        Assert.Equal(OperationStatus.Rejected, observed!.Status, "off-owner processing is rejected");
        Assert.Equal(ErrorCode.OwnerThreadViolation, observed.Error!.Code, "typed owner-thread violation");
        Assert.Equal(0, handlerCalls, "off-owner processing never invokes the handler");
        Assert.Equal(0, processor.CachedCount, "the rejected call is not cached");
    }
}
