using System;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public sealed class OrdinaryDoorRouteWitness : Plugin
{
    private int owner;

    public override void OnEnabled()
    {
        owner = Environment.CurrentManagedThreadId;
        Events.DoorInteracted(value => Record("typed", value));
        Console.WriteLine("DOOR_ROUTE_WITNESS enable");
    }

    public override void OnDoorInteracted(DoorInteractedEvent value) => Record("virtual", value);
    public override void OnDisabled() => Console.WriteLine("DOOR_ROUTE_WITNESS disable");

    private void Record(string stage, DoorInteractedEvent value)
    {
        if (Environment.CurrentManagedThreadId != owner)
            throw new InvalidOperationException("Door notification did not run on the enabling owner.");
        Console.WriteLine(FormattableString.Invariant(
            $"DOOR_ROUTE_WITNESS {stage};{value.DoorNetId};{value.ColliderId};{value.ConnectionId};{value.NetId};{value.PlayerId};{value.PlayerIncarnation};{(value.Opened ? 1 : 0)}"));
    }
}
