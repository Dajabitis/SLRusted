using SLForge.SDK.Plugin;
using SLForge.SDK.World.SceneWire;

namespace SLForge.SDK.World;

/// <summary>Server callbacks. Override ReceivesUpdates to request explicit budgeted updates.</summary>
public abstract class Component
{
    internal SceneObject Owner { get; private set; } = null!;
    internal long Key { get; private set; }
    internal bool WantsUpdate => ReceivesUpdates;
    bool enabled = true;
    bool active;

    internal void Attach(SceneObject obj, long key) => (Owner, Key) = (obj, key);

    void Check()
    {
        if (Owner == null) throw new InvalidOperationException("Component is not attached");
        Owner.Scope.Check();
        if (!Owner.Scope.Instances.ContainsKey(Key))
            throw new ServiceCallException("stale_scene_handle", "Component is retired");
    }

    public SceneObject Object { get { Check(); return Owner; } }
    public SceneTransform Transform => Object.Transform;
    public bool Enabled
    {
        get { Check(); return enabled; }
        set
        {
            Check();
            var scope = Owner.Scope;
            scope.CheckMutation();
            var signals = SceneScope.Done(scope.Wire.Enable(Key, value));
            enabled = value;
            scope.Dispatch(signals);
        }
    }

    protected virtual bool ReceivesUpdates => false;
    protected virtual void Awake() { }
    protected virtual void OnEnable() { }
    protected virtual void OnUpdate(float deltaSeconds) { }
    protected virtual void OnDisable() { }
    protected virtual void OnDestroy() { }

    internal void Invoke(ScenePhase phase, float delta)
    {
        switch (phase)
        {
            case ScenePhase.Awake: Awake(); break;
            case ScenePhase.Enable: active = true; OnEnable(); break;
            case ScenePhase.Update: if (active) OnUpdate(delta); break;
            // A failed Awake never reached OnEnable.
            case ScenePhase.Disable: if (active) { active = false; OnDisable(); } break;
            case ScenePhase.Destroy: OnDestroy(); break;
            default: throw new InvalidDataException("Invalid component phase");
        }
    }
}

internal sealed class SceneScope(object tag)
{
    internal readonly SceneCommands Wire = new();
    internal readonly SortedDictionary<long, Component> Instances = new();
    readonly int thread = System.Environment.CurrentManagedThreadId;
    bool retired;
    long inside;
    bool terminalCallback;
    bool destroyRequested;

    internal static T Done<T>(Task<T> reply) => reply.IsCompleted
        ? reply.GetAwaiter().GetResult()
        : throw new InvalidOperationException("Scene methods require synchronous owner dispatch");

    internal void Check()
    {
        if (retired || thread != System.Environment.CurrentManagedThreadId ||
            !ReferenceEquals(tag, SlForgeNative.SubscriptionTag))
            throw new ServiceCallException("stale_epoch", "Scene is outside its original live owner scope");
    }

    internal void CheckMutation()
    {
        Check();
        if (inside != 0)
            throw new InvalidOperationException("Schedule structural edits outside callbacks or destroy the current object");
    }

    internal void Destroy(long id)
    {
        Check();
        if (inside == id)
        {
            if (!terminalCallback) destroyRequested = true;
            return;
        }
        CheckMutation();
        Dispatch(Done(Wire.Destroy(id)));
    }

    static string MethodOf(ScenePhase phase) => phase == ScenePhase.Awake ? nameof(ScenePhase.Awake) : $"On{phase}";

    // One bounded native result per operation. Process nested removals before
    // pending notifications; stale update entries are skipped without callbacks.
    internal void Dispatch(IReadOnlyList<SceneSignal> signals, float delta = 0)
    {
        if (signals.Count == 0) return;
        var stack = new Stack<SceneSignal>(signals.Count);
        void Push(IReadOnlyList<SceneSignal> batch)
        {
            for (int i = batch.Count - 1; i >= 0; i--) stack.Push(batch[i]);
        }
        Exception? error = null;
        Push(signals);
        while (stack.TryPop(out var signal))
        {
            if (!Instances.TryGetValue(signal.Id, out var item)) continue;
            bool failed = false;
            // Native removal emits adjacent Disable/Destroy for the same component.
            // A plain Disable remains allowed to request deferred self-destruction.
            bool terminal = signal.Phase == ScenePhase.Destroy ||
                (signal.Phase == ScenePhase.Disable && stack.TryPeek(out var next) &&
                    next.Id == signal.Id && next.Phase == ScenePhase.Destroy);
            terminalCallback = terminal;
            inside = item.Owner.Id;
            destroyRequested = false;
            try
            {
                using (MethodCosts.Measure(PluginCosts.IsMeasured ? MethodCosts.NameOf(item.GetType(), MethodOf(signal.Phase)) : null))
                    item.Invoke(signal.Phase, delta);
            }
            catch (Exception e) { failed = true; error ??= e; }
            finally
            {
                inside = 0;
                terminalCallback = false;
                if (signal.Phase == ScenePhase.Destroy) Instances.Remove(signal.Id);
            }
            if (retired || terminal) continue;
            try
            {
                if (failed) Push(Done(Wire.Remove(item.Key)));
                else if (destroyRequested) Push(Done(Wire.Destroy(item.Owner.Id)));
            }
            catch (ServiceCallException e) when (e.Code == "stale_scene_handle")
            {
                // Already retiring; the same batch contains the terminal Destroy.
            }
            catch (Exception e) { error ??= e; }
        }
        if (error != null) throw new InvalidOperationException("Scene callback failed", error);
    }

    internal void Retire()
    {
        if (retired) return;
        retired = true;
        try { Dispatch(Done(Wire.Retire())); }
        finally
        {
            Instances.Clear();
            Wire.Dispose();
        }
    }
}
