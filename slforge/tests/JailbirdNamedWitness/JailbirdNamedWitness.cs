using System.Globalization;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

/// <summary>Shared Named SDK2 owner-thread trace shell for the two Jailbird probes.</summary>
public abstract class JailbirdNamedProbe : Plugin
{
    private string? logPath;
    private int ownerThread;

    public override void OnEnabled()
    {
        logPath = Environment.GetEnvironmentVariable("SLFORGE_JAILBIRD_LOG")
            ?? throw new InvalidOperationException("Missing witness path.");
        ownerThread = Environment.CurrentManagedThreadId;
        Subscribe();
        Write(Lifecycle("enable"));
    }

    protected abstract void Subscribe();

    public override void OnDisabled() => Write(Lifecycle("disable"));

    private string Lifecycle(string kind) =>
        FormattableString.Invariant($"{kind};{Id};{GetType().Name}");

    protected void Write(string record)
    {
        if (Environment.CurrentManagedThreadId != ownerThread)
            throw new InvalidOperationException("Wrong witness owner thread.");
        File.AppendAllText(logPath!, record + "\n");
    }

    protected static string Identity(int connection, uint net, int player, ulong incarnation) =>
        FormattableString.Invariant($"{connection};{net};{player};{incarnation}");

    protected static string DamageBits(float damage) =>
        BitConverter.SingleToUInt32Bits(damage).ToString("x8", CultureInfo.InvariantCulture);
}

public sealed class JailbirdActiveProbe : JailbirdNamedProbe
{
    protected override void Subscribe()
    {
        Events.Inventory.JailbirdAttacked(value =>
        {
            var identity = value.IncarnationIdentity;
            if (identity.ConnectionId != value.ConnectionId || identity.NetId != value.NetId ||
                identity.PlayerId != value.PlayerId || identity.Incarnation != value.PlayerIncarnation)
                throw new InvalidOperationException("JailbirdAttacked identity mismatch.");
            var actor = Identity(value.ConnectionId, value.NetId, value.PlayerId, value.PlayerIncarnation);
            Write(FormattableString.Invariant(
                $"typed;66;{actor};{value.Serial};{(value.Charged ? 1 : 0)};{(value.HitPlayer ? 1 : 0)};{DamageBits(value.Damage)}"));
        });
        Events.Inventory.JailbirdExploded(value =>
        {
            var identity = value.IncarnationIdentity;
            if (identity.ConnectionId != value.ConnectionId || identity.NetId != value.NetId ||
                identity.PlayerId != value.PlayerId || identity.Incarnation != value.PlayerIncarnation)
                throw new InvalidOperationException("JailbirdExploded identity mismatch.");
            var actor = Identity(value.ConnectionId, value.NetId, value.PlayerId, value.PlayerIncarnation);
            Write(FormattableString.Invariant($"typed;67;{actor};{value.Serial}"));
        });
    }
}

/// <summary>Loaded generation with zero Jailbird subscriptions.</summary>
public sealed class JailbirdIdleProbe : JailbirdNamedProbe
{
    protected override void Subscribe() { }
}
