using System;
using System.IO;
using SLForge.SDK.Plugin;

public abstract class MicroHidNamedLifecycle : Plugin
{
    private string? logPath;
    private int ownerThread;

    public override void OnEnabled()
    {
        logPath = Environment.GetEnvironmentVariable("SLFORGE_MICROHID_NAMED_LOG")
            ?? throw new InvalidOperationException("Missing witness path.");
        ownerThread = Environment.CurrentManagedThreadId;
        Subscribe();
        Write("enable");
    }

    protected abstract void Subscribe();

    public override void OnDisabled() => Write("disable");

    protected void Write(string record)
    {
        if (Environment.CurrentManagedThreadId != ownerThread)
            throw new InvalidOperationException("Wrong witness owner thread.");
        File.AppendAllText(logPath!, record + "\n");
    }
}

public sealed class MicroHidNamedProbe : MicroHidNamedLifecycle
{
    protected override void Subscribe()
    {
        _ = Events.Inventory.MicroHidExploded(value => Write(FormattableString.Invariant(
            $"typed;72;{value.ConnectionId};{value.NetId};{value.PlayerId};{value.PlayerIncarnation};{value.Serial}")));
        _ = Events.Inventory.MicroHidWindDown(value => Write(FormattableString.Invariant(
            $"typed;73;{value.ConnectionId};{value.NetId};{value.PlayerId};{value.PlayerIncarnation};{value.Serial};{BitConverter.SingleToInt32Bits(value.Readiness)}")));
    }
}

public sealed class MicroHidNamedIdleProbe : MicroHidNamedLifecycle
{
    protected override void Subscribe() { }
}
