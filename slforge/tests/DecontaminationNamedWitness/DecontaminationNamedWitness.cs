using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class DecontaminationNamedLifecycle : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_DECON_NAMED_LOG")
            ?? throw new InvalidOperationException("Missing witness path.");
        owner = Environment.CurrentManagedThreadId;
        Append("enable");
    }

    public override void OnDisabled() => Append("disable");

    protected void Append(string record)
    {
        if (Environment.CurrentManagedThreadId != owner) throw new InvalidOperationException("Wrong owner thread.");
        File.AppendAllText(file!, record + "\n");
    }
}

public sealed class DecontaminationNamedIdleWitness : DecontaminationNamedLifecycle { }

public sealed class DecontaminationNamedWitness : DecontaminationNamedLifecycle
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.Facility.DecontaminationPhaseChanged(v => Record(v));
    }

    private void Record(DecontaminationPhaseChangedEvent v) =>
        Append(FormattableString.Invariant($"typed;38;{v.PhaseIndex};{unchecked((uint)BitConverter.SingleToInt32Bits(v.Elapsed)):X8}"));
}
