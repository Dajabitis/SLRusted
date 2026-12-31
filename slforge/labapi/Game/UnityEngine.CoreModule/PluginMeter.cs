using System.Diagnostics;
using System.Reflection;

namespace UnityEngine;

/// <summary>
/// Measures how long the code of each plugin runs. What another plugin does meanwhile, such as in an
/// event that the first one causes, counts for the other one only.
/// </summary>
internal static class PluginMeter
{
    /// <summary>Gets the plugin, what it did, and how long that took in ticks of <see cref="Stopwatch"/>.</summary>
    internal static Action<string, string, long>? Report;

    /// <summary>What turns inside the running one have taken.</summary>
    [ThreadStatic] private static long _inner;

    internal static Turn Measure(string? plugin, string operation) =>
        plugin is null || Report is null ? default : new Turn(plugin, operation);

    internal static string? NameOf(MemberInfo? code) => (code as Type ?? code?.DeclaringType)?.Assembly.GetName().Name;

    /// <summary>
    /// A method as it is in the source, such as <c>EventHandlers.Loop()</c>. The compiler puts lambdas and
    /// iterators into types of its own, such as <c>EventHandlers.&lt;Loop&gt;d__5</c>.
    /// </summary>
    internal static string Describe(MemberInfo code)
    {
        Type? owner = code.DeclaringType;
        while (owner is not null && owner.Name.StartsWith('<'))
            owner = owner.DeclaringType;
        string method = code.Name;
        int end = method.IndexOf('>');
        if (method.StartsWith('<') && end > 1)
            method = method[1..end];
        return owner is null ? $"{method}()" : $"{Describe(owner)}.{method}()";
    }

    /// <summary>The name of a type, without how many parameters it has.</summary>
    internal static string Describe(Type type) => type.Name.Split('`')[0];

    /// <summary>Lasts until it is disposed.</summary>
    internal readonly ref struct Turn
    {
        private readonly string? _plugin;
        private readonly string _operation;
        private readonly long _started, _outer;

        internal Turn(string plugin, string operation)
        {
            _plugin = plugin;
            _operation = operation;
            _outer = _inner;
            _inner = 0;
            _started = Stopwatch.GetTimestamp();
        }

        public void Dispose()
        {
            if (_plugin is null)
                return;
            long took = Stopwatch.GetTimestamp() - _started;
            Report?.Invoke(_plugin, _operation, Math.Max(0, took - _inner));
            _inner = _outer + took;
        }
    }
}
