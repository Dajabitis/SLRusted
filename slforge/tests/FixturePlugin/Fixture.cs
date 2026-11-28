using SLForge.SDK;

public sealed class Fixture : Plugin
{
    public override void OnEnabled() => Write("enabled");
    public override void OnDisabled() => Write("disabled");
    EntityHandle? previousPlayer;
    EntityHandle? previousObject;
    EntityHandle? currentPlayer;
    EntityHandle? currentObject;
    public override void OnPlayerAdded(PlayerEvent player)
    {
        Write("added:" + player.ConnectionId);
        if (System.Environment.GetEnvironmentVariable("SLFORGE_TEST_HANDLES") != "1") return;
        if (previousPlayer is { } oldPlayer)
            Write(SlForgeGame.TryGetPlayer(oldPlayer, out _) ? "stale-player-fail" : "stale-player-ok");
        if (previousObject is { } oldObject)
            Write(SlForgeGame.ObjectExists(oldObject) ? "stale-object-fail" : "stale-object-ok");
        if (!SlForgeGame.TryGetPlayer(player.ConnectionId, out var current) ||
            !SlForgeGame.TryGetObject(player.NetId, out var obj))
            throw new System.InvalidOperationException("Could not resolve current handles");
        currentPlayer = current.Handle;
        currentObject = obj.Handle;
    }
    public override void OnPlayerJoined(PlayerEvent player) => Write("joined:" + player.ConnectionId);
    public override void OnPlayerLeaving(PlayerEvent player)
    {
        Write("leaving:" + player.ConnectionId);
        previousPlayer = currentPlayer;
        previousObject = currentObject;
    }
    public override void OnBeforeDamage(BeforeDamageEvent damage)
    {
        Write("damage:" + damage.Damage);
        if (damage.Damage == 10) damage.SetDamage(5);
        if (damage.Damage == 20) damage.Cancel();
        if (damage.Damage == 30) System.Threading.Thread.Sleep(1500);
        if (damage.Damage == 40) damage.SetDamage(double.NaN);
    }

    static void Write(string text)
    {
        var path = System.Environment.GetEnvironmentVariable("SLFORGE_TEST_LOG");
        if (path is not null) System.IO.File.AppendAllText(path, text + "\n");
    }
}

public sealed class FailingFixture : Plugin
{
    public override void OnEnabled() => throw new System.InvalidOperationException("enable failed");
    public override void OnDisabled() { }
}
