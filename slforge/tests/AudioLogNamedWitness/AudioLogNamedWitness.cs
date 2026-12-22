using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class AudioLogNamedLifecycle : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_AUDIO_LOG_NAMED_LOG")
            ?? throw new InvalidOperationException("Missing witness path.");
        owner = Environment.CurrentManagedThreadId;
        Append("enable");
    }

    public override void OnDisabled() => Append("disable");

    protected void Append(string record)
    {
        if (Environment.CurrentManagedThreadId != owner)
            throw new InvalidOperationException("Wrong owner thread.");
        File.AppendAllText(file!, record + "\n");
    }
}

public sealed class AudioLogNamedIdleWitness : AudioLogNamedLifecycle { }

public sealed class AudioLogNamedOffWitness : AudioLogNamedLifecycle
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        var subscription = Events.Facility.AudioLogPlaybackStarted(_ =>
        {
            throw new InvalidOperationException("Disposed audio log subscription was invoked.");
        });
        subscription.Dispose();
        Append("disposed");
    }
}

public sealed class AudioLogNamedWitness : AudioLogNamedLifecycle
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.Facility.AudioLogPlaybackStarted(value =>
            Append(FormattableString.Invariant($"typed;{value.AudioLogNetId}")));
    }
}
