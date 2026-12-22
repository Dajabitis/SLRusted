using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public class IdlePlayerLeavingWitness : Plugin
{
    private string? log;
    public override void OnEnabled()
    {
        log = Environment.GetEnvironmentVariable("SLFORGE_PLAYER_LEAVING_LOG") ?? throw new InvalidOperationException();
        Mark("enable");
    }
    public override void OnDisabled() => Mark("disable");
    protected void Mark(string row) => File.AppendAllText(log!, row + "\n");
}

public sealed class PlayerLeavingWitness : IdlePlayerLeavingWitness
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        // Same actor receipt on the existing Joined route, no live player lookup.
        Events.Player.JoinedSnapshot(v => Mark("joined;" + Actor(v)));
        Events.Player.Leaving(v => Mark("typed;" + Actor(v)));
    }
    private static string Actor(PlayerEvent v) => FormattableString.Invariant(
        $"{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation}");
}
