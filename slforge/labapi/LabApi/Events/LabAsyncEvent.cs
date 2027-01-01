using System.Reflection;
using LabApi.Features.Console;
using LabApi.Loader.Features.Plugins.Enums;

namespace LabApi.Events
{
    // From the LabAPI that ServerQueue comes with, not from Northwood's.
    public delegate Task LabAsyncEventHandler<in TEventArgs>(TEventArgs ev) where TEventArgs : EventArgs;

    public interface ILabAsyncEventArgs
    {
        /// <summary>Whether the handlers that are left are not asked any more.</summary>
        bool IsPropagationStopped { get; }
    }

    /// <summary>An event whose handlers may take their time, one after another.</summary>
    public sealed class LabAsyncEvent<TEventArgs> : IHandlers where TEventArgs : EventArgs
    {
        private readonly HandlerList<LabAsyncEventHandler<TEventArgs>> _handlers = new();

        public static LabAsyncEvent<TEventArgs> operator +(LabAsyncEvent<TEventArgs> labEvent, LabAsyncEventHandler<TEventArgs> handler)
        {
            labEvent._handlers.Add(handler);
            return labEvent;
        }

        public static LabAsyncEvent<TEventArgs> operator -(LabAsyncEvent<TEventArgs> labEvent, LabAsyncEventHandler<TEventArgs> handler)
        {
            labEvent._handlers.Remove(handler);
            return labEvent;
        }

        public void Add(LabAsyncEventHandler<TEventArgs> handler, LoadPriority priority = LoadPriority.Medium) => _handlers.Add(handler, priority);
        public void Remove(LabAsyncEventHandler<TEventArgs> handler) => _handlers.Remove(handler);

        internal bool IsUsed => !_handlers.IsEmpty;
        bool IHandlers.IsUsed => IsUsed;
        void IHandlers.Clear() => _handlers.Clear();
        void IHandlers.Add(Delegate handler) => _handlers.Add((LabAsyncEventHandler<TEventArgs>)handler);
        void IHandlers.Remove(Delegate handler) => _handlers.Remove((LabAsyncEventHandler<TEventArgs>)handler);

        /// <summary>Ends when all have been asked. One that fails is named in the console and ends it with its error.</summary>
        internal async Task InvokeAsync(TEventArgs args)
        {
            foreach (LabAsyncEventHandler<TEventArgs> handler in _handlers.All)
            {
                if (args is ILabAsyncEventArgs { IsPropagationStopped: true })
                    return;
                string plugin = handler.Method.DeclaringType?.Assembly.GetName().Name ?? "LabAPI";
                try
                {
                    string? outer = Logger.Running;
                    Logger.Running = plugin;
                    Task work;
                    try
                    {
                        using (UnityEngine.PluginMeter.Measure(plugin, UnityEngine.PluginMeter.Describe(handler.Method)))
                            work = handler(args) ?? Task.CompletedTask;
                    }
                    finally { Logger.Running = outer; }
                    await work;
                }
                catch (Exception e) when (e is not OperationCanceledException)
                {
                    Logger.Write(plugin, "ERROR", $"Event handler {handler.Method.Name} failed: {e}");
                    throw;
                }
            }
        }
    }
}
