using System;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class PickupWitnessBase : Plugin
{
    private readonly Guid instance = Guid.NewGuid();
    private int ownerThread;
    private int typedCount;
    private int virtualCount;

    public override void OnEnabled()
    {
        ownerThread = Environment.CurrentManagedThreadId;
        Events.ItemPickedUp(ObserveTyped);
        Emit("enable", "");
    }

    public override void OnDisabled() =>
        Emit("disable", FormattableString.Invariant($"{typedCount},{virtualCount}"));

    public override void OnItemPickedUp(ItemPickedUpEvent value)
    {
        virtualCount++;
        Observe("virtual", value);
    }

    private void ObserveTyped(ItemPickedUpEvent value)
    {
        typedCount++;
        Observe("typed", value);
    }

    private void Observe(string route, ItemPickedUpEvent value) =>
        Emit(route, FormattableString.Invariant(
            $"{value.ConnectionId},{value.NetId},{value.PlayerId},{value.PlayerIncarnation},{value.Serial},{(int)value.ItemType},{value.PickupNetId},{(value.FromLocker ? 1 : 0)},{(int)value.Source}"));

    private void Emit(string stage, string payload)
    {
        if (Environment.CurrentManagedThreadId != ownerThread)
            throw new InvalidOperationException("Pickup changed the managed owner thread.");
        Console.WriteLine(FormattableString.Invariant($"SLFORGE_PICKUP_WITNESS:{instance:N}:{Id}:{stage}:{payload}"));
    }
}

public sealed class PickupWitness : PickupWitnessBase { }
