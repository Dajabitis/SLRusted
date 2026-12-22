using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class PlayerTeleportedNamedLifecycle : Plugin
{
    private string? file;
    private int owner;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_PLAYER_TELEPORTED_NAMED_LOG")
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

public sealed class PlayerTeleportedNamedIdleWitness : PlayerTeleportedNamedLifecycle { }

public sealed class PlayerTeleportedNamedWitness : PlayerTeleportedNamedLifecycle
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.Player.Teleported(Record);
    }

    private void Record(PlayerTeleportedEvent v) =>
        Append(FormattableString.Invariant($"typed;40;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{BitConverter.SingleToInt32Bits(v.From.X)};{BitConverter.SingleToInt32Bits(v.From.Y)};{BitConverter.SingleToInt32Bits(v.From.Z)};{BitConverter.SingleToInt32Bits(v.To.X)};{BitConverter.SingleToInt32Bits(v.To.Y)};{BitConverter.SingleToInt32Bits(v.To.Z)}"));
}
