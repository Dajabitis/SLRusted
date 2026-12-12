namespace SLForge.SDK.Plugin;

/// <summary>
/// Process-wide SLForge logger for library code and plugins without a scoped logger.
/// Plugin code usually prefers the per-plugin <see cref="Plugin.Log"/> instance.
/// </summary>
public static class Log
{
    static void Write(string level, string message)
    {
        ArgumentNullException.ThrowIfNull(message);
        if (message.Length > 4096) message = message[..4096];
        Console.Error.WriteLine($"[SLForge] {level}: {message}");
    }

    public static void Debug(string message) => Write("DEBUG", message);
    public static void Info(string message) => Write("INFO", message);
    public static void Warn(string message) => Write("WARN", message);
    public static void Error(string message) => Write("ERROR", message);
}
