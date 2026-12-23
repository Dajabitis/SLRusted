using System;
using System.Collections.Generic;
using System.Threading;

namespace SLForge.NextGen.Runtime.Lifecycle;

/// <summary>
/// A generation-scoped composite of disposable registrations. Add returns a
/// child lease: disposing the child removes the registration from the composite
/// and disposes the inner disposable exactly once; disposing the composite
/// disposes every remaining child (reverse order of addition). Idempotent and
/// safe from any thread.
/// </summary>
/// <remarks>
/// This is the convenience path for plugins that already hold an
/// <see cref="IDisposable"/> per feature. The composite itself can be entered
/// into a <see cref="GenerationLeaseRegistry"/> so unload revokes the whole tree
/// with one registration.
/// </remarks>
public sealed class GenerationCompositeDisposable : IDisposable
{
    private readonly object _gate = new();
    private readonly List<Slot> _slots = new();
    private bool _disposed;
    private Exception? _lastDisposeError;

    /// <summary>First exception thrown by an inner Dispose during the last composite dispose, if any.</summary>
    public Exception? LastDisposeError
    {
        get
        {
            lock (_gate)
            {
                return _lastDisposeError;
            }
        }
    }

    /// <summary>Number of registrations not yet disposed.</summary>
    public int Count
    {
        get
        {
            lock (_gate)
            {
                return _slots.Count;
            }
        }
    }

    /// <summary>True once the composite has been disposed.</summary>
    public bool IsDisposed
    {
        get
        {
            lock (_gate)
            {
                return _disposed;
            }
        }
    }

    /// <summary>
    /// Adds a disposable to the composite. The returned child lease disposes only
    /// that registration. On a disposed composite, <paramref name="inner"/> is
    /// disposed immediately and an already-disposed child is returned. A null
    /// inner disposable is allowed and yields a no-op child.
    /// </summary>
    public GenerationLease Add(IDisposable? inner, string kind = "registration")
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(kind);
        var slot = new Slot(this, inner);
        var child = new GenerationLease(kind, default(GenerationId), () => Remove(slot), _ => { });
        lock (_gate)
        {
            if (_disposed)
            {
                child.Dispose();
                return child;
            }

            slot.Child = child;
            _slots.Add(slot);
            return child;
        }
    }

    /// <summary>
    /// Adds an action as a disposable registration. The action runs at most once,
    /// either when the child lease is disposed or when the composite is disposed.
    /// </summary>
    public GenerationLease Add(Action onDispose, string kind = "registration")
    {
        ArgumentNullException.ThrowIfNull(onDispose);
        return Add(new ActionDisposable(onDispose), kind);
    }

    /// <summary>Disposes every remaining registration in reverse order. Idempotent.</summary>
    public void Dispose()
    {
        List<Slot> snapshot;
        lock (_gate)
        {
            if (_disposed)
            {
                return;
            }

            _disposed = true;
            snapshot = new List<Slot>(_slots);
            _slots.Clear();
        }

        for (var i = snapshot.Count - 1; i >= 0; i--)
        {
            // Disposing through the child lease marks the returned handle revoked
            // as well as disposing the inner resource; Slot.DisposeInner isolates
            // exceptions so one failing registration cannot abort the rest.
            snapshot[i].Child?.Dispose();
        }
    }

    private void Remove(Slot slot)
    {
        lock (_gate)
        {
            _slots.Remove(slot);
        }

        slot.DisposeInner();
    }

    private void RecordDisposeError(Exception error)
    {
        lock (_gate)
        {
            _lastDisposeError ??= error;
        }
    }

    private sealed class Slot
    {
        private readonly IDisposable? _inner;
        private readonly GenerationCompositeDisposable _owner;
        private int _disposed;

        public Slot(GenerationCompositeDisposable owner, IDisposable? inner)
        {
            _owner = owner;
            _inner = inner;
        }

        public GenerationLease? Child { get; set; }

        public void DisposeInner()
        {
            if (Interlocked.Exchange(ref _disposed, 1) != 0)
            {
                return;
            }

            try
            {
                _inner?.Dispose();
            }
            catch (Exception ex)
            {
                _owner.RecordDisposeError(ex);
            }
        }
    }

    private sealed class ActionDisposable : IDisposable
    {
        private Action? _action;

        public ActionDisposable(Action action) => _action = action;

        public void Dispose() => Interlocked.Exchange(ref _action, null)?.Invoke();
    }
}
