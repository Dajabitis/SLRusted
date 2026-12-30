namespace SLForge.SDK.Events;

internal interface IGenerationEventChannel
{
    void Clear();
}

/// <summary>
/// One event's subscription list with copy-on-write dispatch.
/// The sorted handler array is rebuilt only when subscriptions change and is
/// published with a volatile write; dispatch reads it lock-free, so the hot
/// path performs no allocation, sorting or locking. Each entry carries a
/// lease: dispatch increments the in-flight count before invoking and
/// re-checks disposal, while Dispose/Clear marks the entry disposed and
/// (from a thread that is not itself dispatching this channel) waits for
/// in-flight invocations to finish. A callback already holding a lease
/// may finish during self-disposal; disposal prevents acquisition of new
/// leases. Subscribing during dispatch takes effect on the next dispatch.
/// A distinct channel may dispatch synchronously, but a channel already
/// on this thread's dispatch stack is rejected through the error callback.
/// </summary>
internal sealed class EventChannel<T>(Action? onChanged = null, string? name = null, Action<string, Exception>? reportError = null) : IGenerationEventChannel
{
    private sealed class Entry(Action<T> handler, int priority, long sequence)
    {
        public Action<T> Handler { get; } = handler;
        public int Priority { get; } = priority;
        public long Sequence { get; } = sequence;
        public int Disposed;
        public int InFlight;
    }

    private readonly object gate = new();
    private readonly List<Entry> entries = new();
    private readonly HashSet<Entry> retiring = new();
    private volatile Entry[] snapshot = Array.Empty<Entry>();
    private long sequence;
    private bool stopped;

    [ThreadStatic]
    private static EventChannel<T>? outerDispatch;

    // The usual single-channel path does not allocate. Additional storage
    // is used only for actual nested channels with the same payload type.
    [ThreadStatic]
    private static List<EventChannel<T>>? nestedDispatches;

    private bool IsDispatchingHere() =>
        ReferenceEquals(outerDispatch, this) || nestedDispatches?.Contains(this) == true;

    private bool TryBeginDispatch()
    {
        if (outerDispatch is null)
        {
            outerDispatch = this;
            return true;
        }
        if (IsDispatchingHere()) return false;
        (nestedDispatches ??= []).Add(this);
        return true;
    }

    private void EndDispatch()
    {
        if (ReferenceEquals(outerDispatch, this))
        {
            outerDispatch = null;
            return;
        }

        // LIFO scope: RemoveAt clears the reference retained by the list.
        var nested = nestedDispatches!;
        nested.RemoveAt(nested.Count - 1);
    }

    public IDisposable Subscribe(Action<T> handler, int priority)
    {
        ArgumentNullException.ThrowIfNull(handler);
        Entry entry;
        lock (gate)
        {
            if (stopped)
                throw new ObjectDisposedException(nameof(IPluginEvents), "Plugin generation has unloaded");
            if (sequence == long.MaxValue)
                throw new InvalidOperationException("Subscription sequence exhausted");
            entry = new Entry(handler, priority, sequence++);
            entries.Add(entry);
            PublishLocked();
        }
        onChanged?.Invoke();
        return new Subscription(this, entry);
    }

    private void PublishLocked()
    {
        if (entries.Count == 0)
        {
            snapshot = Array.Empty<Entry>();
            return;
        }
        var copy = entries.ToArray();
        Array.Sort(copy, static (a, b) =>
            b.Priority != a.Priority
                ? b.Priority.CompareTo(a.Priority)
                : a.Sequence.CompareTo(b.Sequence));
        snapshot = copy;
    }

    public bool HasSubscribers => snapshot.Length != 0;

    private bool TryEnter(Entry entry)
    {
        if (Volatile.Read(ref entry.Disposed) != 0) return false;
        Interlocked.Increment(ref entry.InFlight);
        if (Volatile.Read(ref entry.Disposed) != 0)
        {
            Exit(entry);
            return false;
        }
        return true;
    }

    private void Exit(Entry entry)
    {
        if (Interlocked.Decrement(ref entry.InFlight) == 0 && Volatile.Read(ref entry.Disposed) != 0)
        {
            lock (gate) retiring.Remove(entry);
        }
    }

    private static void WaitDrained(Entry entry)
    {
        // Only called from threads not dispatching this channel; a handler
        // disposing its own token on the dispatch thread skips the wait.
        while (Volatile.Read(ref entry.InFlight) > 0) Thread.Yield();
    }

    internal void Publish(T value) =>
        Dispatch(value, (Report: reportError ?? throw new InvalidOperationException("Missing generation error reporter"), Name: name!),
            static (state, error) => state.Report(state.Name, error));

    public void Dispatch(T value, Action<Exception> onError) =>
        Dispatch(value, onError, static (handler, error) => handler(error));

    internal void Dispatch<TErrorState>(T value, TErrorState errorState, Action<TErrorState, Exception> reportError)
    {
        if (!TryBeginDispatch())
        {
            reportError(errorState, new InvalidOperationException("Nested dispatch of the same event is not allowed"));
            return;
        }
        try
        {
            foreach (var entry in snapshot)
            {
                if (!TryEnter(entry)) continue;
                try { entry.Handler(value); }
                catch (Exception error) { reportError(errorState, error); }
                finally { Exit(entry); }
            }
        }
        finally { EndDispatch(); }
    }

    /// <summary>
    /// Staged dispatch: each handler runs against a snapshot of the mutable
    /// args state; a throwing handler's partial mutations (including Cancel)
    /// are rolled back before the error is reported, while valid mutations
    /// from earlier handlers stand. When <paramref name="validate"/> is
    /// given, a handler leaving invalid state is rolled back the same way.
    /// </summary>
    public void DispatchStaged<TState>(T value, Func<T, TState> capture,
        Action<T, TState> restore, Action<Exception> onError,
        Func<T, TState, bool>? validate = null)
    {
        if (!TryBeginDispatch())
        {
            onError(new InvalidOperationException("Nested dispatch of the same event is not allowed"));
            return;
        }
        try
        {
            foreach (var entry in snapshot)
            {
                if (!TryEnter(entry)) continue;
                try
                {
                    var state = capture(value);
                    try
                    {
                        entry.Handler(value);
                        if (validate is not null && !validate(value, state))
                        {
                            restore(value, state);
                            onError(new ArgumentOutOfRangeException(nameof(value),
                                "Staged mutation left invalid argument state; handler changes were rolled back"));
                        }
                    }
                    catch (Exception error)
                    {
                        restore(value, state);
                        onError(error);
                    }
                }
                finally { Exit(entry); }
            }
        }
        finally { EndDispatch(); }
    }

    public void Clear()
    {
        Entry[] drained;
        lock (gate)
        {
            stopped = true;
            foreach (var entry in entries) MarkRetiredLocked(entry);
            drained = entries.Concat(retiring).Distinct().ToArray();
            entries.Clear();
            snapshot = Array.Empty<Entry>();
        }
        FinishRemoval(drained, notify: true);
    }

    private void FinishRemoval(ReadOnlySpan<Entry> removed, bool notify)
    {
        try
        {
            if (notify) onChanged?.Invoke();
        }
        finally
        {
            if (!IsDispatchingHere())
                foreach (var entry in removed) WaitDrained(entry);
        }
    }

    private void Remove(Entry entry)
    {
        bool removed;
        lock (gate)
        {
            MarkRetiredLocked(entry);
            removed = entries.Remove(entry);
            if (removed) PublishLocked();
        }
        FinishRemoval([entry], notify: removed);
    }

    private void MarkRetiredLocked(Entry entry)
    {
        Interlocked.Exchange(ref entry.Disposed, 1);
        if (Volatile.Read(ref entry.InFlight) != 0) retiring.Add(entry);
    }

    private sealed class Subscription(EventChannel<T> channel, Entry subscribed) : IDisposable
    {
        // A retained disposed token must not root the channel's plugin-generation callbacks.
        private EventChannel<T>? owner = channel;
        Entry? entry = subscribed;

        public void Dispose()
        {
            var current = Interlocked.Exchange(ref entry, null);
            if (current is null) return;

            // Only the thread which takes the entry owns removal. Its local reference
            // preserves the channel through retirement/draining while the token releases it.
            var currentOwner = Interlocked.Exchange(ref owner, null)!;
            currentOwner.Remove(current);
        }
    }
}
