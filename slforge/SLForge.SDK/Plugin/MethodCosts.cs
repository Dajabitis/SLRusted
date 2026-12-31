using System.Diagnostics;
using System.Reflection;

namespace SLForge.SDK.Plugin;

/// <summary>
/// Measures the methods of a plugin where the SDK calls them. The SDK does not know which plugin that
/// is; the host does, and takes the methods when it records the call that they were part of.
/// </summary>
internal static class MethodCosts
{
    [ThreadStatic] private static List<(string Method, long Started, long Took)>? done;
    /// <summary>What was measured inside the running method, which is not its own time.</summary>
    [ThreadStatic] private static long inner;
    [ThreadStatic] private static int depth;

    /// <summary>
    /// A method as it is in the source, such as <c>EventHandlers.OnSpawned()</c>. The compiler puts lambdas
    /// into types of its own, such as <c>EventHandlers.&lt;&gt;c.&lt;OnSpawned&gt;b__0</c>. Null for what is the SDK's own.
    /// </summary>
    internal static string? NameOf(Delegate code)
    {
        MethodInfo method = code.Method;
        if (method.Module.Assembly == typeof(MethodCosts).Assembly) return null;
        Type? owner = method.DeclaringType;
        while (owner is not null && owner.Name.StartsWith('<')) owner = owner.DeclaringType;
        string name = method.Name;
        int end = name.IndexOf('>');
        if (name.StartsWith('<') && end > 1) name = name[1..end];
        return owner is null ? $"{name}()" : NameOf(owner, name);
    }

    internal static string NameOf(Type type, string method) => $"{type.Name.Split('`')[0]}.{method}()";

    /// <summary>Lasts until it is disposed. Nothing is measured without a name.</summary>
    internal static Turn Measure(string? method) =>
        method is null || !PluginCosts.IsMeasured ? default : new Turn(method);

    /// <summary>Another plugin that the running method has called took this long.</summary>
    internal static void AddInner(long ticks)
    {
        if (depth != 0) inner += ticks;
    }

    /// <summary>Gives the methods that ran since <paramref name="started"/>, one at a time.</summary>
    internal static bool TryTake(long started, out string method, out long ticks)
    {
        if (done is { Count: > 0 } && done[^1].Started >= started)
        {
            (method, _, ticks) = done[^1];
            done.RemoveAt(done.Count - 1);
            return true;
        }
        (method, ticks) = (string.Empty, 0);
        // What is left then was not part of any call that is recorded.
        if (depth == 0) done?.Clear();
        return false;
    }

    internal readonly ref struct Turn
    {
        private readonly string? method;
        private readonly long started, outer;

        internal Turn(string method)
        {
            this.method = method;
            outer = inner;
            inner = 0;
            depth++;
            started = Stopwatch.GetTimestamp();
        }

        public void Dispose()
        {
            if (method is null) return;
            long took = Stopwatch.GetTimestamp() - started;
            (done ??= []).Add((method, started, Math.Max(0, took - inner)));
            inner = outer + took;
            if (--depth == 0) inner = 0;
        }
    }
}
