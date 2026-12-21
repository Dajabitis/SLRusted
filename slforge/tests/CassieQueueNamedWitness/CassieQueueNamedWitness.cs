using System;
using System.Globalization;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class CassieQueueNamedLifecycle : Plugin
{
    private string? logPath;
    private int ownerThread;

    public override void OnEnabled()
    {
        logPath = Environment.GetEnvironmentVariable("SLFORGE_CASSIE_QUEUE_LOG")
            ?? throw new InvalidOperationException("Missing witness log path.");
        ownerThread = Environment.CurrentManagedThreadId;
        Subscribe();
        Write("enable");
    }

    protected abstract void Subscribe();

    public override void OnDisabled() => Write("disable");

    protected void Write(string row)
    {
        if (Environment.CurrentManagedThreadId != ownerThread)
            throw new InvalidOperationException("Wrong witness owner thread.");
        File.AppendAllText(logPath!, row + "\n");
    }
}

public sealed class CassieQueueIdleProbe : CassieQueueNamedLifecycle
{
    protected override void Subscribe() { }
}

public sealed class CassieQueueActiveProbe : CassieQueueNamedLifecycle
{
    protected override void Subscribe() => Events.Communication.CassieAnnouncementQueued(value =>
    {
        var mode = (int)value.SubtitleMode;
        var bits = BitConverter.SingleToInt32Bits(value.Priority).ToString("x8", CultureInfo.InvariantCulture);
        Write(FormattableString.Invariant(
            $"typed;53;{value.Content}|{(value.Background ? 1 : 0)}|{mode}|{value.SubtitleMode}|{bits}"));
    });
}
