using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class VoiceObservationsLifecycle : Plugin
{
    private string? log;
    private int owner;

    public override void OnEnabled()
    {
        log = Environment.GetEnvironmentVariable("SLFORGE_VOICE_OBSERVATIONS_LOG")
            ?? throw new InvalidOperationException("Missing witness path.");
        if (!Path.IsPathFullyQualified(log))
            throw new InvalidOperationException("Expected an absolute witness path.");
        owner = Environment.CurrentManagedThreadId;
        Write("enable");
    }

    public override void OnDisabled() => Write("disable");

    protected void Write(string row)
    {
        if (Environment.CurrentManagedThreadId != owner)
            throw new InvalidOperationException("Wrong owner thread.");
        File.AppendAllText(log!, row + "\n");
    }
}

public sealed class VoiceObservationsNamedWitness : VoiceObservationsLifecycle
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.Communication.VoiceChannelChanged(OnChannel);
        Events.Communication.MuteFlagsChanged(OnMute);
        Events.Communication.VoiceStartedTransmitting(OnStarted);
    }

    private void OnChannel(VoiceChannelChangedEvent v) =>
        Write(FormattableString.Invariant($"typed;60;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{(int)v.Channel}"));

    private void OnMute(MuteFlagsChangedEvent v) =>
        Write(FormattableString.Invariant($"typed;61;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{(int)v.Flags}"));

    private void OnStarted(VoiceStartedTransmittingEvent v) =>
        Write(FormattableString.Invariant($"typed;70;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation}"));
}

public sealed class VoiceObservationsNamedIdleWitness : VoiceObservationsLifecycle { }
