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
        Events.PlayerJoined(v => Mark("joined;" + Actor(v)));
        Events.PlayerLeaving(v => Mark("typed;" + Actor(v)));
    }
    public override void OnPlayerLeaving(PlayerEvent value) => Mark("virtual;" + Actor(value));
    private static string Actor(PlayerEvent v) => FormattableString.Invariant(
        $"{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation}");
}
