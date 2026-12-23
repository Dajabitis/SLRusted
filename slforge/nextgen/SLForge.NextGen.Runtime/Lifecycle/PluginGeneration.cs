using System;
using System.Threading;
using System.Threading.Tasks;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Scheduling;
using SLForge.NextGen.Runtime.Threading;

namespace SLForge.NextGen.Runtime.Lifecycle;

/// <summary>
/// One generation of a plugin: a stable <see cref="GenerationId"/>, a state
/// machine (Created, Enabled, Draining, Disabled, Unloaded), a generation-owned
/// registration ledger and a count of in-flight callbacks.
/// </summary>
/// <remarks>
/// <para>Lifecycle contract:</para>
/// <list type="bullet">
/// <item>Only <see cref="GenerationState.Enabled"/> accepts new work. Callbacks are
/// admitted through <see cref="TryEnterCallback"/>; they run under an owned
/// <see cref="CallbackScope"/>, so the in-flight count cannot leak even when the
/// callback throws.</item>
/// <item><see cref="TryBeginDrain"/> stops new admissions and returns a task that
/// completes once the in-flight callbacks finish; the generation then becomes
/// Disabled. Disabled generations never resume.</item>
/// <item><see cref="TryUnload"/> revokes every lease in the ledger. If callbacks are
/// in flight the generation becomes Draining first and unload completes when they
/// return; the unload is idempotent and its revoke actions run exactly once,
/// outside the generation lock and in reverse registration order.</item>
/// <item>After unload the id is dead forever: registration and callback admission
/// are rejected, and the scheduler treats the generation as invalid.</item>
/// </list>
/// <para>Threading: state and counters are guarded by a private lock that is never
/// held across a callback or a revoke action. Callbacks run on the caller's
/// thread; the generation does not move them and does not wait on them
/// synchronously. The optional <see cref="OwnerThreadGuard"/> is exposed for
/// callers that want the owner-thread contract, but it is not enforced here
/// because the event bus may dispatch from the game loop while tests drive the
/// generation from their own thread.</para>
/// </remarks>
public sealed class PluginGeneration : IGenerationOwnership, IEventOwner, IEventRevocationBinding, IDisposable
{
    private readonly object _sync = new();
    private readonly GenerationLeaseRegistry _leases;
    private readonly IGameClock _clock;
    private GenerationState _state;
    private int _activeCallbacks;
    private bool _pendingUnload;
    private bool _unloadInitiated;
    private long _enabledAtTick = -1;
    private long _unloadedAtTick = -1;
    private TaskCompletionSource? _drainCompletion;
    private TaskCompletionSource? _unloadCompletion;
    private Action? _onDrained;

    /// <summary>
    /// Allocates a new id for <paramref name="pluginId"/>. The generation starts
    /// in <see cref="GenerationState.Created"/>.
    /// </summary>
    public PluginGeneration(string pluginId, IGameClock? clock = null, OwnerThreadGuard? ownerThread = null)
        : this(GenerationId.New(pluginId), clock, ownerThread)
    {
    }

    /// <summary>Creates a generation with an explicit id (for tests and restores).</summary>
    public PluginGeneration(GenerationId id, IGameClock? clock = null, OwnerThreadGuard? ownerThread = null)
    {
        if (id.IsNone)
        {
            throw new ArgumentException("A generation requires a concrete id.", nameof(id));
        }

        Id = id;
        _clock = clock ?? GameClock.Shared;
        OwnerThread = ownerThread ?? OwnerThreadGuard.Capture(id.PluginId);
        _leases = new GenerationLeaseRegistry(id);
    }

    /// <summary>The stable generation identity.</summary>
    public GenerationId Id { get; }

    public string PluginId => Id.PluginId;

    /// <summary>Generation number, as seen by the event bus.</summary>
    public long Generation => Id.Value;

    /// <summary>True only while Enabled. Drain/Disable/Unload all make it false.</summary>
    public bool IsActive
    {
        get
        {
            lock (_sync)
            {
                return _state == GenerationState.Enabled;
            }
        }
    }

    public GenerationState State
    {
        get
        {
            lock (_sync)
            {
                return _state;
            }
        }
    }

    public bool IsUnloaded
    {
        get
        {
            lock (_sync)
            {
                return _state == GenerationState.Unloaded;
            }
        }
    }

    /// <summary>Clock used to stamp enable/drain/unload transitions.</summary>
    public IGameClock Clock => _clock;

    /// <summary>Optional owner-thread guard captured for this generation.</summary>
    public OwnerThreadGuard OwnerThread { get; }

    /// <summary>Generation-owned registration ledger. Unload revokes it.</summary>
    public GenerationLeaseRegistry Leases => _leases;

    /// <summary>Number of callbacks currently in flight.</summary>
    public int ActiveCallbacks
    {
        get
        {
            lock (_sync)
            {
                return _activeCallbacks;
            }
        }
    }

    /// <summary>Tick of the Enable transition, or -1 if never enabled.</summary>
    public long EnabledAtTick
    {
        get
        {
            lock (_sync)
            {
                return _enabledAtTick;
            }
        }
    }

    /// <summary>Tick of the Unloaded transition, or -1 if not unloaded.</summary>
    public long UnloadedAtTick
    {
        get
        {
            lock (_sync)
            {
                return _unloadedAtTick;
            }
        }
    }

    /// <summary>Completes when the generation reaches Unloaded. Replaced per unload only once.</summary>
    public Task UnloadTask
    {
        get
        {
            lock (_sync)
            {
                _unloadCompletion ??= NewCompletion();
                return _unloadCompletion.Task;
            }
        }
    }

    /// <summary>Completes when full unload has finished; same task as <see cref="UnloadTask"/>.</summary>
    public Task Completion => UnloadTask;

    /// <summary>
    /// True for the transitions the state machine permits. Exposed so callers and
    /// tests can assert the contract without reproducing it:
    /// Created -> Enabled | Unloaded; Enabled -> Draining | Disabled | Unloaded;
    /// Draining -> Disabled | Unloaded; Disabled -> Draining | Unloaded;
    /// Unloaded -> (none). Disabled -> Draining exists so that an unload requested
    /// while a callback is still in flight can wait for it.
    /// </summary>
    public static bool IsValidTransition(GenerationState from, GenerationState to)
    {
        return (from, to) switch
        {
            (GenerationState.Created, GenerationState.Enabled) => true,
            (GenerationState.Created, GenerationState.Unloaded) => true,
            (GenerationState.Enabled, GenerationState.Draining) => true,
            (GenerationState.Enabled, GenerationState.Disabled) => true,
            (GenerationState.Enabled, GenerationState.Unloaded) => true,
            (GenerationState.Draining, GenerationState.Disabled) => true,
            (GenerationState.Draining, GenerationState.Unloaded) => true,
            (GenerationState.Disabled, GenerationState.Draining) => true,
            (GenerationState.Disabled, GenerationState.Unloaded) => true,
            _ => false
        };
    }

    /// <summary>
    /// Installs <paramref name="onDrained"/> to run once the generation reaches
    /// Disabled after a drain. A later call replaces the previous registration
    /// (last registration wins); pass null to clear it. The action is invoked
    /// outside the lock; an exception it throws is swallowed so teardown of the
    /// generation is not blocked. Intended for the event bus to revoke
    /// subscriptions when a drain completes. Note: unload does not need this hook
    /// when subscriptions are bound through the revocation binding — the unload
    /// revokes them directly.
    /// </summary>
    public void SetOnDrained(Action? onDrained)
    {
        lock (_sync)
        {
            _onDrained = onDrained;
        }
    }

    /// <summary>Created -> Enabled. Returns false (no exception) for any other state.</summary>
    public bool Enable()
    {
        lock (_sync)
        {
            if (_state != GenerationState.Created)
            {
                return false;
            }

            _state = GenerationState.Enabled;
            _enabledAtTick = _clock.Tick;
            return true;
        }
    }

    /// <summary>Created -> Enabled, or throws <see cref="GenerationNotActiveException"/>.</summary>
    public void ThrowIfCannotEnable(string operation = "Enable")
    {
        lock (_sync)
        {
            if (_state != GenerationState.Created)
            {
                throw new GenerationNotActiveException(Id, _state, operation);
            }
        }
    }

    /// <summary>Enabled or Draining -> Disabled. Returns false from any other state.</summary>
    public bool Disable()
    {
        TaskCompletionSource? drained = null;
        lock (_sync)
        {
            if (_state != GenerationState.Enabled && _state != GenerationState.Draining)
            {
                return false;
            }

            _state = GenerationState.Disabled;
            if (_drainCompletion is not null)
            {
                drained = _drainCompletion;
                _drainCompletion = null;
            }
        }

        drained?.TrySetResult();
        return true;
    }

    /// <summary>
    /// Stops admitting new callbacks. Returns true the first time, with a task
    /// that completes when the generation becomes Disabled; false if the
    /// generation is not Enabled or Draining. If no callback is in flight the
    /// transition to Disabled happens before returning and the task is complete.
    /// </summary>
    public bool TryBeginDrain(out Task drainCompletion)
    {
        TaskCompletionSource? completed = null;
        Action? onDrained = null;
        lock (_sync)
        {
            if (_state != GenerationState.Enabled && _state != GenerationState.Draining)
            {
                drainCompletion = Task.CompletedTask;
                return false;
            }

            _state = GenerationState.Draining;
            _drainCompletion ??= NewCompletion();
            if (_activeCallbacks == 0 && !_pendingUnload)
            {
                _state = GenerationState.Disabled;
                completed = _drainCompletion;
                _drainCompletion = null;
                if (_state == GenerationState.Disabled)
                {
                    onDrained = _onDrained;
                }
            }

            drainCompletion = completed?.Task ?? _drainCompletion!.Task;
        }

        completed?.TrySetResult();
        if (onDrained is not null)
        {
            InvokeObserver(onDrained);
        }

        return true;
    }

    /// <summary>Starts a drain and returns its completion task.</summary>
    public Task DrainAsync()
    {
        TryBeginDrain(out var task);
        return task;
    }

    /// <summary>
    /// Admits one callback if the generation is Enabled. The returned scope must
    /// be disposed when the callback returns; disposing it is what decrements the
    /// in-flight count. Returns null when the generation is not admitting work.
    /// </summary>
    public CallbackScope? TryEnterCallback(string operation = "callback")
    {
        lock (_sync)
        {
            if (_state != GenerationState.Enabled)
            {
                return null;
            }

            _activeCallbacks++;
            return new CallbackScope(this);
        }
    }

    /// <summary>
    /// Runs <paramref name="callback"/> if the generation admits work. Returns
    /// false without invoking the callback otherwise. Exceptions from the callback
    /// propagate unchanged after the in-flight count is released.
    /// </summary>
    public bool TryExecuteCallback(string operation, Action callback)
    {
        ArgumentNullException.ThrowIfNull(callback);
        var scope = TryEnterCallback(operation);
        if (scope is null)
        {
            return false;
        }

        using (scope)
        {
            callback();
        }

        return true;
    }

    /// <summary>
    /// Runs <paramref name="callback"/> if the generation admits work; otherwise
    /// throws <see cref="GenerationNotActiveException"/> naming
    /// <paramref name="operation"/>.
    /// </summary>
    public void ExecuteCallback(string operation, Action callback)
    {
        ArgumentNullException.ThrowIfNull(callback);
        var scope = TryEnterCallback(operation);
        if (scope is null)
        {
            throw new GenerationNotActiveException(Id, State, operation);
        }

        using (scope)
        {
            callback();
        }
    }

    /// <summary>
    /// Registers a revocable resource against the generation. Only an Enabled
    /// generation accepts registrations; a dead or draining generation throws
    /// <see cref="GenerationNotActiveException"/> so late registrations cannot
    /// leak. The lease is auto-revoked on unload.
    /// </summary>
    public GenerationLease RegisterLease(string kind, Action revoke)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(kind);
        ArgumentNullException.ThrowIfNull(revoke);
        lock (_sync)
        {
            if (_state != GenerationState.Enabled)
            {
                throw new GenerationNotActiveException(Id, _state, "RegisterLease");
            }

            return _leases.Register(kind, revoke);
        }
    }

    /// <summary>Non-throwing variant of <see cref="RegisterLease"/>.</summary>
    public bool TryRegisterLease(string kind, Action revoke, out GenerationLease? lease)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(kind);
        ArgumentNullException.ThrowIfNull(revoke);
        lock (_sync)
        {
            if (_state != GenerationState.Enabled)
            {
                lease = null;
                return false;
            }

            lease = _leases.Register(kind, revoke);
            return true;
        }
    }

    /// <summary>
    /// <see cref="IEventRevocationBinding"/> implementation used by the event bus:
    /// registers <paramref name="revoke"/> as a generation lease of kind
    /// "subscription". Unload revokes it exactly once; disposing the returned
    /// handle unregisters the callback without invoking it. Throws
    /// <see cref="GenerationNotActiveException"/> (an
    /// <see cref="InvalidOperationException"/>) when the generation is not
    /// Enabled, so a late subscription cannot outlive the generation.
    /// </summary>
    public IDisposable BindRevocation(Action revoke)
    {
        ArgumentNullException.ThrowIfNull(revoke);
        return RegisterLease("subscription", revoke);
    }

    /// <summary>
    /// Unloads the generation: starts draining if callbacks are in flight,
    /// transitions to Unloaded and revokes the whole ledger. Idempotent: only the
    /// first call that initiates an unload runs <paramref name="beforeRevoke"/>;
    /// later calls return false and run no hook. The hook runs outside the
    /// generation lock and exactly once, so a hook that throws leaves the
    /// generation unloaded-pending=false and a retry is possible. Returns true
    /// when this call is the one that initiated the unload (the unload may
    /// complete asynchronously if callbacks are in flight; await
    /// <see cref="UnloadTask"/> for completion).
    /// </summary>
    public bool TryUnload(Action? beforeRevoke = null)
    {
        lock (_sync)
        {
            if (_state == GenerationState.Unloaded || _pendingUnload || _unloadInitiated)
            {
                return false;
            }

            _unloadInitiated = true;
        }

        try
        {
            beforeRevoke?.Invoke();
        }
        catch
        {
            lock (_sync)
            {
                _unloadInitiated = false;
            }

            throw;
        }

        return TryUnloadCore();
    }

    /// <summary>Unload variant without a pre-revoke hook.</summary>
    public void Unload() => TryUnload();

    /// <summary>
    /// Idempotent unload that returns a task completing when all revocations have
    /// run (and in-flight callbacks have returned).
    /// </summary>
    public Task UnloadAsync()
    {
        TryUnload();
        return UnloadTask;
    }

    /// <summary>Alias for <see cref="Unload"/>; makes the generation usable in a using block.</summary>
    public void Dispose() => TryUnload();

    /// <summary>Throws <see cref="GenerationNotActiveException"/> unless the generation is Enabled.</summary>
    public void ThrowIfNotActive(string operation)
    {
        lock (_sync)
        {
            if (_state != GenerationState.Enabled)
            {
                throw new GenerationNotActiveException(Id, _state, operation);
            }
        }
    }

    public override string ToString() => $"{Id} ({State})";

    private bool TryUnloadCore()
    {
        GenerationLeaseRegistry? registry = null;
        TaskCompletionSource? unload = null;
        TaskCompletionSource? drained = null;
        Action? onDrained = null;
        lock (_sync)
        {
            if (_state == GenerationState.Unloaded || _pendingUnload)
            {
                return false;
            }

            if (_activeCallbacks > 0)
            {
                _pendingUnload = true;
                _state = GenerationState.Draining;
                _unloadCompletion ??= NewCompletion();
                return true;
            }

            _state = GenerationState.Unloaded;
            _unloadedAtTick = _clock.Tick;
            _unloadCompletion ??= NewCompletion();
            unload = _unloadCompletion;
            registry = _leases;
            if (_drainCompletion is not null)
            {
                drained = _drainCompletion;
                _drainCompletion = null;
            }

            onDrained = _onDrained;
        }

        CompleteUnload(registry!, unload!, drained, onDrained);
        return true;
    }

    internal void ExitCallback()
    {
        GenerationLeaseRegistry? registry = null;
        TaskCompletionSource? unload = null;
        TaskCompletionSource? drained = null;
        Action? onDrained = null;
        lock (_sync)
        {
            if (_activeCallbacks == 0)
            {
                return;
            }

            _activeCallbacks--;
            if (_activeCallbacks != 0)
            {
                return;
            }

            if (_pendingUnload)
            {
                _pendingUnload = false;
                _state = GenerationState.Unloaded;
                _unloadedAtTick = _clock.Tick;
                _unloadCompletion ??= NewCompletion();
                unload = _unloadCompletion;
                registry = _leases;
                if (_drainCompletion is not null)
                {
                    drained = _drainCompletion;
                    _drainCompletion = null;
                }

                onDrained = _onDrained;
            }
            else if (_state == GenerationState.Draining)
            {
                _state = GenerationState.Disabled;
                if (_drainCompletion is not null)
                {
                    drained = _drainCompletion;
                    _drainCompletion = null;
                }

                onDrained = _onDrained;
            }
        }

        if (registry is not null)
        {
            CompleteUnload(registry, unload!, drained, onDrained);
        }
        else
        {
            drained?.TrySetResult();
            if (onDrained is not null)
            {
                InvokeObserver(onDrained);
            }
        }
    }

    private void CompleteUnload(GenerationLeaseRegistry registry, TaskCompletionSource unload, TaskCompletionSource? drained, Action? onDrained)
    {
        try
        {
            registry.RevokeAll();
        }
        finally
        {
            drained?.TrySetResult();
            unload.TrySetResult();
        }

        if (onDrained is not null)
        {
            InvokeObserver(onDrained);
        }
    }

    private static void InvokeObserver(Action action)
    {
        try
        {
            action();
        }
        catch
        {
            // An observer must never prevent a lifecycle transition from completing.
        }
    }

    private static TaskCompletionSource NewCompletion() =>
        new(TaskCreationOptions.RunContinuationsAsynchronously);

    /// <summary>
    /// Admission token for one in-flight callback. Disposing it decrements the
    /// generation's in-flight count exactly once. A scope left undisposed keeps
    /// the generation Draining forever, so consumers should always use
    /// <see cref="PluginGeneration.TryExecuteCallback"/> or a using block.
    /// </summary>
    public sealed class CallbackScope : IDisposable
    {
        private PluginGeneration? _generation;

        internal CallbackScope(PluginGeneration generation) => _generation = generation;

        /// <summary>True once disposed.</summary>
        public bool IsDisposed => Volatile.Read(ref _generation) is null;

        public void Dispose() => Interlocked.Exchange(ref _generation, null)?.ExitCallback();
    }
}
