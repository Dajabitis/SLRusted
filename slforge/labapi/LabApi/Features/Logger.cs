using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.Loader;

namespace LabApi.Features.Console;

/// <summary>Lines in the server console, under the name of the plugin that writes them.</summary>
public static class Logger
{
    /// <summary>
    /// The plugin that runs right now. A log call at the very end of its method can replace the
    /// method's own frame, and then the caller looks like the bridge.
    /// </summary>
    internal static string? Running;

    [MethodImpl(MethodImplOptions.NoInlining)]
    public static void Debug(object message, bool canBePrinted = true)
    {
        if (canBePrinted)
            Write(Assembly.GetCallingAssembly(), "DEBUG", message);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    public static void Info(object message) => Write(Assembly.GetCallingAssembly(), "INFO", message);

    [MethodImpl(MethodImplOptions.NoInlining)]
    public static void Warn(object message) => Write(Assembly.GetCallingAssembly(), "WARN", message);

    [MethodImpl(MethodImplOptions.NoInlining)]
    public static void Error(object message) => Write(Assembly.GetCallingAssembly(), "ERROR", message);

    /// <summary>The color is the server's choice.</summary>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static void Raw(string message, ConsoleColor color) => Write(Assembly.GetCallingAssembly(), "INFO", message);

    private static void Write(Assembly plugin, string level, object? message)
    {
        bool isPlugin = AssemblyLoadContext.GetLoadContext(plugin) != AssemblyLoadContext.GetLoadContext(typeof(Logger).Assembly);
        Write((isPlugin ? plugin.GetName().Name : Running) ?? "LabAPI", level, message);
    }

    internal static void Write(string source, string level, object? message) =>
        System.Console.Error.WriteLine(Line(source, level, message));

    /// <summary>LabAPI and then the plugin, whose own mark at the start of the text would be a second one.</summary>
    internal static string Line(string source, string level, object? message)
    {
        string text = message?.ToString() ?? string.Empty;
        if (source == "LabAPI")
            return $"[SLForge:LabAPI] {level}: {text}";
        string mark = $"[{source}]";
        while (text.StartsWith(mark, StringComparison.OrdinalIgnoreCase))
            text = text[mark.Length..].TrimStart(' ', ':');
        return $"[SLForge:LabAPI] {level}: {mark} {text}";
    }
}
