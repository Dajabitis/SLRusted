namespace SLForge.SDK.Plugin;

/// <summary>
/// Lets a plugin that runs others, such as the LabAPI bridge, say how long each of them took. The
/// server measures the plugins it runs by itself.
/// </summary>
public static class PluginCosts
{
    /// <summary>Set by the host while it measures: plugin, operation, and how long it took in ticks of <c>Stopwatch</c>.</summary>
    internal static Action<string, string, long>? Sink;

    /// <summary>Whether anything is done with what is reported.</summary>
    public static bool IsMeasured => Sink is not null;

    /// <param name="ticks">Of <see cref="System.Diagnostics.Stopwatch"/>.</param>
    public static void Report(string plugin, string operation, long ticks)
    {
        MethodCosts.AddInner(ticks);
        Sink?.Invoke(plugin, operation, ticks);
    }
}
