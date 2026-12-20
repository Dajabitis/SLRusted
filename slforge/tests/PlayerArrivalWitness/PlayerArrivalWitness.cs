using System;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public sealed class PlayerArrivalWitness : Plugin
{
    private int thread;
    public override void OnEnabled()
    {
        thread = Environment.CurrentManagedThreadId;
        Events.PlayerAdded(value => Write("added", "typed", value));
        Events.PlayerJoined(value => Write("joined", "typed", value));
        Console.WriteLine("ARRIVAL:enabled");
    }
    public override void OnPlayerAdded(PlayerEvent value) => Write("added", "virtual", value);
    public override void OnPlayerJoined(PlayerEvent value) => Write("joined", "virtual", value);
    public override void OnDisabled() => Console.WriteLine("ARRIVAL:disabled");
    private void Write(string fact, string surface, PlayerEvent value)
    {
        if (Environment.CurrentManagedThreadId != thread)
            throw new InvalidOperationException("Arrival left plugin owner thread.");
        Console.WriteLine(FormattableString.Invariant(
            $"ARRIVAL:{fact}:{surface}:{value.ConnectionId}:{value.NetId}:{value.PlayerId}:{value.PlayerIncarnation}"));
    }
}
