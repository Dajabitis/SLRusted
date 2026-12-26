namespace UnityEngine;

public enum LogType { Error, Assert, Warning, Log, Exception }

public static class Application
{
    public delegate void LogCallback(string condition, string stackTrace, LogType type);

    public static event LogCallback? logMessageReceived;
    /// <summary>As <see cref="logMessageReceived"/>, also from other threads.</summary>
    public static event LogCallback? logMessageReceivedThreaded;

    public static bool isPlaying => true;

    internal static void Tell(string condition, string stackTrace, LogType type)
    {
        logMessageReceivedThreaded?.Invoke(condition, stackTrace, type);
        logMessageReceived?.Invoke(condition, stackTrace, type);
    }

    internal static void Forget() => (logMessageReceived, logMessageReceivedThreaded) = (null, null);
}

/// <summary>The console gets warnings and errors. The rest is only for <see cref="Application"/>, as on the game's own server.</summary>
public static class Debug
{
    /// <summary>The console, which the bridge knows.</summary>
    internal static Action<LogType, string> Print = (_, _) => { };

    /// <summary>A component that fails in every frame is named once.</summary>
    private static readonly HashSet<string> Failures = [];

    public static void Log(object? message) => Write(LogType.Log, message);
    public static void Log(object? message, Object? context) => Write(LogType.Log, message);
    public static void LogWarning(object? message) => Write(LogType.Warning, message);
    public static void LogWarning(object? message, Object? context) => Write(LogType.Warning, message);
    public static void LogError(object? message) => Write(LogType.Error, message);
    public static void LogError(object? message, Object? context) => Write(LogType.Error, message);
    public static void LogException(Exception exception) => Write(LogType.Exception, exception);
    public static void LogException(Exception exception, Object? context) => Write(LogType.Exception, exception);
    public static void LogFormat(string format, params object[] args) => Log(string.Format(format, args));
    public static void LogWarningFormat(string format, params object[] args) => LogWarning(string.Format(format, args));
    public static void LogErrorFormat(string format, params object[] args) => LogError(string.Format(format, args));

    private static void Write(LogType type, object? message)
    {
        string text = message?.ToString() ?? "Null";
        if (type != LogType.Log)
            Print(type, text);
        Tell(type, message);
    }

    /// <summary>Only for those who listen; the console has it from elsewhere.</summary>
    internal static void Tell(LogType type, object? message)
    {
        if (message is Exception error)
            Application.Tell($"{error.GetType().Name}: {error.Message}", error.StackTrace ?? string.Empty, type);
        else
            Application.Tell(message?.ToString() ?? "Null", string.Empty, type);
    }

    internal static void Fail(MonoBehaviour behaviour, string method, Exception error)
    {
        if (Failures.Add($"{behaviour.GetType().FullName}.{method} {error.GetType()}"))
            Print(LogType.Exception, $"{behaviour.GetType().Name}.{method} failed, which is only told once: {error}");
        Tell(LogType.Exception, error);
    }

    internal static void Forget() => Failures.Clear();
}
