using System;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public sealed class OrdinaryDoorRouteWitness : Plugin
{
    private int owner;
    private string? pairLog;

    public override void OnEnabled()
    {
        owner = Environment.CurrentManagedThreadId;
        Events.DoorInteracted(value => Record("typed", value));
        pairLog = Environment.GetEnvironmentVariable("SLFORGE_FACILITY_PAIR_LOG");
        if (pairLog is not null)
        {
            Events.ElevatorUsed(value => Elevator("typed", value));
            Events.LockerToggled(value => Locker("typed", value));
            Pair("enable");
        }
        Console.WriteLine("DOOR_ROUTE_WITNESS enable");
    }

    public override void OnDoorInteracted(DoorInteractedEvent value) => Record("virtual", value);
    public override void OnDisabled()
    {
        Pair("disable");
        Console.WriteLine("DOOR_ROUTE_WITNESS disable");
    }

    public override void OnElevatorUsed(ElevatorUsedEvent value) => Elevator("virtual", value);
    public override void OnLockerToggled(LockerToggledEvent value) => Locker("virtual", value);

    private void Elevator(string stage, ElevatorUsedEvent v) => Pair(FormattableString.Invariant(
        $"{stage};27;{v.ElevatorNetId};{v.ColliderId};{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation}"));

    private void Locker(string stage, LockerToggledEvent v) => Pair(FormattableString.Invariant(
        $"{stage};28;{v.LockerNetId};{v.Chamber};{v.ColliderId};{(v.Opened ? 1 : 0)};{v.ConnectionId};{v.NetId};{v.PlayerId};{v.PlayerIncarnation}"));

    private void Pair(string line)
    {
        if (pairLog is null) return;
        if (Environment.CurrentManagedThreadId != owner)
            throw new InvalidOperationException("Facility callback escaped the owner.");
        System.IO.File.AppendAllText(pairLog, line + "\n");
    }

    private void Record(string stage, DoorInteractedEvent value)
    {
        if (Environment.CurrentManagedThreadId != owner)
            throw new InvalidOperationException("Door notification did not run on the enabling owner.");
        Console.WriteLine(FormattableString.Invariant(
            $"DOOR_ROUTE_WITNESS {stage};{value.DoorNetId};{value.ColliderId};{value.ConnectionId};{value.NetId};{value.PlayerId};{value.PlayerIncarnation};{(value.Opened ? 1 : 0)}"));
    }
}
