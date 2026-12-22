using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public class WaveSpawnedNamedWitness : Plugin
{
    private string? logPath;

    public override void OnEnabled()
    {
        logPath = Environment.GetEnvironmentVariable("SLFORGE_WAVE_SPAWNED_LOG")
            ?? throw new InvalidOperationException("Missing witness path.");
        Events.Player.RoleChanged(value => Mark("typed;" + Role(value)));
        if (ObserveWave) Events.Server.WaveSpawned(value => Mark("typed;" + Wave(value)));
        Mark("enable");
    }

    protected virtual bool ObserveWave => true;

    public override void OnDisabled() => Mark("disable");

    private static string Role(RoleChangedEvent v) => FormattableString.Invariant(
        $"role;{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation};{(int)v.PreviousRole};{(int)v.NewRole};{unchecked((byte)(int)v.SpawnFlags)};{v.ChangeReason}");

    private static string Wave(WaveSpawnedEvent v) => FormattableString.Invariant($"wave;{(int)v.Wave};{v.Spawned}");

    private void Mark(string row) => File.AppendAllText(logPath!, row + "\n");
}

public sealed class WaveIdleWitness : WaveSpawnedNamedWitness
{
    protected override bool ObserveWave => false;
}
