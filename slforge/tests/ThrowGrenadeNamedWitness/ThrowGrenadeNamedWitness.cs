using System.Globalization;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

/// Named #49/#65 reference witness. It copies only SDK2 typed payload values
/// and never resolves a Player from a managed event callback.
public class ThrowGrenadeNamedWitness : Plugin
{
    private string? logPath;
    private int ownerThread;

    public override void OnEnabled()
    {
        logPath = Environment.GetEnvironmentVariable("SLFORGE_THROW_GRENADE_NAMED_LOG")
            ?? throw new InvalidOperationException("Missing witness path.");
        ownerThread = Environment.CurrentManagedThreadId;
        if (Observe) Subscribe();
        Mark("enable");
    }

    protected virtual bool Observe => true;

    private void Subscribe()
    {
        Events.Inventory.ThrowableThrown(value => Mark(FormattableString.Invariant(
            $"typed;49;{value.ConnectionId};{value.NetId};{value.PlayerId};{value.PlayerIncarnation};{value.Serial};{(int)value.ItemType};{value.ProjectileNetId};{(value.Full ? 1 : 0)};{(value.Cooked ? 1 : 0)}")));
        Events.Inventory.GrenadeExploded(value =>
        {
            var attacker = value.AttackerIdentity is { } id
                ? FormattableString.Invariant($"{id.ConnectionId};{id.NetId};{id.PlayerId};{id.Incarnation}")
                : "-";
            var connection = value.AttackerConnectionId.HasValue
                ? value.AttackerConnectionId.Value.ToString(CultureInfo.InvariantCulture)
                : "-1";
            Mark(FormattableString.Invariant(
                $"typed;65;{connection};{attacker};{BitConverter.SingleToInt32Bits(value.Position.X):X8};{BitConverter.SingleToInt32Bits(value.Position.Y):X8};{BitConverter.SingleToInt32Bits(value.Position.Z):X8}"));
        });
    }

    public override void OnDisabled() => Mark("disable");

    private void Mark(string row)
    {
        if (Environment.CurrentManagedThreadId != ownerThread)
            throw new InvalidOperationException("Wrong witness owner thread.");
        File.AppendAllText(logPath!, row + "\n");
    }
}

/// Control with the same lifecycle rows but no #49/#65 subscriptions.
public sealed class ThrowGrenadeIdleWitness : ThrowGrenadeNamedWitness
{
    protected override bool Observe => false;
}
