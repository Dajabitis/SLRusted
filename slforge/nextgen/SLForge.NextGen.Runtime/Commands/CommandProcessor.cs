using System;
using System.Collections.Generic;
using SLForge.NextGen.Runtime.Results;

namespace SLForge.NextGen.Runtime.Commands;

/// <summary>
/// An idempotent, bounded, generation- and round-scoped command processor.
/// </summary>
/// <typeparam name="TCommand">The command payload type.</typeparam>
/// <typeparam name="TResult">The success payload type returned by the handler.</typeparam>
/// <remarks>
/// <para>
/// <b>Idempotency.</b> The first result returned by the handler for a command id in the current
/// generation and round epoch is cached. A later command with the same id is never passed to the handler
/// again while that generation and round remain current: <see cref="Process"/> returns the cached result
/// unchanged (including its original <see cref="OperationResult{T}.Status"/>). A synchronous
/// reentrant replay of an in-flight command is rejected without invoking the handler or caching
/// the temporary rejection; later replays return the original completed result. If the handler
/// changes the generation or round, its original result returns to its caller but is not cached
/// in the new scope. Handler failures and handler faults are also cached in a retained scope,
/// so an uncertain outcome is never silently reapplied. To retry, issue a new
/// command id; a round change clears the cache, so a reused id can execute again in the new round.
/// Rejected envelopes, expired generations/rounds, and off-owner calls are not cached.
/// </para>
/// <para>
/// <b>Bounded memory.</b> At most <see cref="CommandProcessorOptions.Capacity"/> results are retained
/// (least-recently-used eviction). Evicting an entry means a replay with that command id would execute
/// again, so capacity must be sized above the maximum number of in-flight command ids for the generation
/// (the default 1024). A round change via <see cref="AdvanceRound"/> or
/// <see cref="BeginGeneration"/>, a generation change via <see cref="BeginGeneration"/>, and
/// <see cref="ClearGeneration"/> purge entries explicitly.
/// </para>
/// <para>
/// <b>Concurrency.</b> This type is NOT thread-safe and takes no locks. Every call must run on the
/// generation owner thread. The generation/lifecycle layer (event pipeline) owns admission; this processor
/// enforces generation/round scoping against its configured current generation/round and can optionally
/// check an owner thread id via <see cref="CommandProcessorOptions.OwnerThreadId"/>. Do not share an
/// instance across generations or call it concurrently.
/// </para>
/// <para>
/// <b>Non-throwing.</b> Handler exceptions are caught, isolated, and returned as a
/// <see cref="OperationStatus.Rejected"/> failure with <see cref="ErrorCode.HandlerFault"/> (cached for
/// that command id). The handler may have applied side effects before throwing, so this failure does not
/// claim that state is unchanged; the uncertain outcome is not retried under the same command id.
/// <see cref="Process"/> itself never throws for command outcomes.
/// </para>
/// </remarks>
public sealed class CommandProcessor<TCommand, TResult>
{
    private sealed class CacheEntry
    {
        public CacheEntry(CacheKey key, OperationResult<TResult> result)
        {
            Key = key;
            Result = result;
        }

        public CacheKey Key { get; }

        public OperationResult<TResult> Result { get; }
    }

    private readonly record struct CacheKey(string GenerationId, string CommandId);

    private readonly Func<CommandEnvelope<TCommand>, OperationResult<TResult>> _handler;
    private readonly Dictionary<CacheKey, LinkedListNode<CacheEntry>> _byKey = new();
    private readonly LinkedList<CacheEntry> _lru = new();
    private readonly HashSet<(CacheKey Key, object Scope)> _inFlight = new();
    private object _scopeToken = new();
    private readonly int _ownerThreadId;
    private string? _currentGenerationId;
    private long? _currentRoundEpoch;

    /// <summary>Creates a processor around <paramref name="handler"/>.</summary>
    /// <param name="handler">The command handler. Invoked at most once per command id while the current
    /// generation and round are retained, unless its entry is evicted, the round changes, or the generation
    /// is cleared.</param>
    /// <param name="options">Optional configuration; defaults to <see cref="CommandProcessorOptions.Default"/>.</param>
    /// <exception cref="ArgumentNullException"><paramref name="handler"/> is <see langword="null"/>.</exception>
    public CommandProcessor(
        Func<CommandEnvelope<TCommand>, OperationResult<TResult>> handler,
        CommandProcessorOptions? options = null)
    {
        ArgumentNullException.ThrowIfNull(handler);
        _handler = handler;
        options ??= CommandProcessorOptions.Default;
        Capacity = options.Capacity;
        _currentGenerationId = options.GenerationId;
        _currentRoundEpoch = options.RoundEpoch;
        _ownerThreadId = options.OwnerThreadId ?? 0;
    }

    /// <summary>The maximum number of cached results.</summary>
    public int Capacity { get; }

    /// <summary>The generation currently accepted, or <see langword="null"/> when unscoped.</summary>
    public string? CurrentGenerationId => _currentGenerationId;

    /// <summary>The round epoch currently accepted, or <see langword="null"/> when unscoped.</summary>
    public long? CurrentRoundEpoch => _currentRoundEpoch;

    /// <summary>The number of cached results.</summary>
    public int CachedCount => _byKey.Count;

    /// <summary>
    /// Processes a command at most once per command id within the current generation and round epoch.
    /// </summary>
    /// <param name="command">The command envelope.</param>
    /// <returns>
    /// The handler's result the first time; the cached original result for a duplicate. Envelope
    /// validation, scope, and off-owner rejections return typed failures without invoking the handler.
    /// </returns>
    public OperationResult<TResult> Process(CommandEnvelope<TCommand> command)
    {
        if (command is null)
        {
            return OperationResult<TResult>.Failure(
                OperationStatus.ValidationFailed,
                OperationError.InvalidCommand("Command must not be null."));
        }

        if (!IsOnOwnerThread())
        {
            return OperationResult<TResult>.Failure(
                OperationStatus.Rejected,
                OperationError.Create(
                    ErrorCode.OwnerThreadViolation,
                    "CommandProcessor must be called on its owner thread."));
        }

        if (!command.Validate(out OperationError? envelopeError))
        {
            return OperationResult<TResult>.Failure(OperationStatus.ValidationFailed, envelopeError);
        }

        if (_currentGenerationId is not null &&
            !string.Equals(command.GenerationId, _currentGenerationId, StringComparison.Ordinal))
        {
            return OperationResult<TResult>.Failure(
                OperationStatus.Expired,
                OperationError.Create(
                    ErrorCode.GenerationMismatch,
                    "The command belongs to a different generation.",
                    new Dictionary<string, string>(StringComparer.Ordinal)
                    {
                        ["expectedGenerationId"] = _currentGenerationId,
                        ["actualGenerationId"] = command.GenerationId,
                    }));
        }

        if (_currentRoundEpoch.HasValue && command.RoundEpoch != _currentRoundEpoch.Value)
        {
            return OperationResult<TResult>.Failure(
                OperationStatus.Expired,
                OperationError.Create(
                    ErrorCode.RoundMismatch,
                    "The command belongs to a different round epoch.",
                    new Dictionary<string, string>(StringComparer.Ordinal)
                    {
                        ["expectedRoundEpoch"] = _currentRoundEpoch.Value.ToString(
                            System.Globalization.CultureInfo.InvariantCulture),
                        ["actualRoundEpoch"] = command.RoundEpoch.ToString(
                            System.Globalization.CultureInfo.InvariantCulture),
                    }));
        }

        var key = new CacheKey(command.GenerationId, command.CommandId);
        if (_byKey.TryGetValue(key, out LinkedListNode<CacheEntry>? existing))
        {
            _lru.Remove(existing);
            _lru.AddFirst(existing);
            return existing.Value.Result;
        }

        // A handler can synchronously re-enter the processor on the owner thread.
        // An in-flight result cannot be replayed until the original handler returns.
        var scope = _scopeToken;
        var pending = (key, scope);
        if (!_inFlight.Add(pending))
        {
            return OperationResult<TResult>.Failure(
                OperationStatus.Rejected,
                OperationError.Create(ErrorCode.Rejected, "The command is already in progress."));
        }

        try
        {
            OperationResult<TResult> result = InvokeHandler(command);
            // A reentrant handler may rotate the generation or round. Returning its
            // actual result is correct, but caching it in the new scope is not.
            if (ReferenceEquals(scope, _scopeToken))
            {
                Insert(key, result);
            }

            return result;
        }
        finally
        {
            _inFlight.Remove(pending);
        }
    }

    /// <summary>
    /// Looks up the cached result for a command id without invoking the handler.
    /// </summary>
    public bool TryGetResult(string generationId, string commandId, out OperationResult<TResult>? result)
    {
        var key = new CacheKey(generationId ?? string.Empty, commandId ?? string.Empty);
        if (_byKey.TryGetValue(key, out LinkedListNode<CacheEntry>? node))
        {
            _lru.Remove(node);
            _lru.AddFirst(node);
            result = node.Value.Result;
            return true;
        }

        result = null;
        return false;
    }

    /// <summary>
    /// Switches the processor to a new generation (and round). Cached results are purged when either the
    /// generation id or the round changes; repeating the same generation id and round preserves the cache.
    /// </summary>
    /// <exception cref="ArgumentException"><paramref name="generationId"/> is blank.</exception>
    /// <exception cref="ArgumentOutOfRangeException"><paramref name="roundEpoch"/> is negative.</exception>
    public void BeginGeneration(string generationId, long roundEpoch)
    {
        if (string.IsNullOrWhiteSpace(generationId))
        {
            throw new ArgumentException("generationId is required.", nameof(generationId));
        }

        if (roundEpoch < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(roundEpoch), roundEpoch, "RoundEpoch must be non-negative.");
        }

        if (!string.Equals(_currentGenerationId, generationId, StringComparison.Ordinal) ||
            _currentRoundEpoch != roundEpoch)
        {
            Clear();
            _scopeToken = new object();
        }

        _currentGenerationId = generationId;
        _currentRoundEpoch = roundEpoch;
    }

    /// <summary>
    /// Advances the accepted round epoch. The new epoch must not be older than the current one. A change
    /// of round clears the command cache.
    /// </summary>
    /// <exception cref="ArgumentOutOfRangeException"><paramref name="roundEpoch"/> is negative or older
    /// than the current epoch.</exception>
    public void AdvanceRound(long roundEpoch)
    {
        if (roundEpoch < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(roundEpoch), roundEpoch, "RoundEpoch must be non-negative.");
        }

        if (_currentRoundEpoch.HasValue && roundEpoch < _currentRoundEpoch.Value)
        {
            throw new ArgumentOutOfRangeException(
                nameof(roundEpoch),
                roundEpoch,
                "RoundEpoch cannot move backwards.");
        }

        if (_currentRoundEpoch == roundEpoch)
        {
            return;
        }

        Clear();
        _scopeToken = new object();
        _currentRoundEpoch = roundEpoch;
    }

    /// <summary>Removes all cached results for <paramref name="generationId"/> (global generation-scoped cleanup).</summary>
    public void ClearGeneration(string generationId)
    {
        if (string.IsNullOrEmpty(generationId))
        {
            return;
        }

        LinkedListNode<CacheEntry>? node = _lru.First;
        while (node is not null)
        {
            LinkedListNode<CacheEntry>? next = node.Next;
            if (string.Equals(node.Value.Key.GenerationId, generationId, StringComparison.Ordinal))
            {
                _byKey.Remove(node.Value.Key);
                _lru.Remove(node);
            }

            node = next;
        }
    }

    /// <summary>Removes all cached results without changing generation or round scoping.</summary>
    public void Clear()
    {
        _byKey.Clear();
        _lru.Clear();
    }

    private OperationResult<TResult> InvokeHandler(CommandEnvelope<TCommand> command)
    {
        try
        {
            OperationResult<TResult>? result = _handler(command);
            if (result is null)
            {
                return OperationResult<TResult>.Failure(
                    OperationStatus.Rejected,
                    OperationError.Create(
                        ErrorCode.HandlerFault,
                        "The command handler returned null instead of an OperationResult."));
            }

            return result;
        }
        catch (Exception exception)
        {
            return OperationResult<TResult>.Failure(
                OperationStatus.Rejected,
                OperationError.Create(
                    ErrorCode.HandlerFault,
                    "The command handler threw an exception; the outcome is unknown and side effects may have occurred. The command will not be retried under the same command id.",
                    new Dictionary<string, string>(StringComparer.Ordinal)
                    {
                        ["exceptionType"] = exception.GetType().FullName ?? exception.GetType().Name,
                        ["exceptionMessage"] = exception.Message,
                        ["commandId"] = command.CommandId,
                    }));
        }
    }

    private void Insert(CacheKey key, OperationResult<TResult> result)
    {
        if (_byKey.ContainsKey(key))
        {
            return;
        }

        var entry = new CacheEntry(key, result);
        LinkedListNode<CacheEntry> node = _lru.AddFirst(entry);
        _byKey.Add(key, node);

        if (_byKey.Count > Capacity)
        {
            LinkedListNode<CacheEntry>? oldest = _lru.Last;
            if (oldest is not null)
            {
                _lru.RemoveLast();
                _byKey.Remove(oldest.Value.Key);
            }
        }
    }

    private bool IsOnOwnerThread()
    {
        return _ownerThreadId == 0 || _ownerThreadId == Environment.CurrentManagedThreadId;
    }
}
