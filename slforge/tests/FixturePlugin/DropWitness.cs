using System;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public abstract class DropWitnessBase : Plugin
{
    private readonly Guid instance = Guid.NewGuid();
    private int ownerThread;
    private int typedCount;
    private int virtualCount;

    public override void OnEnabled()
    {
        ownerThread = Environment.CurrentManagedThreadId;
        Events.ItemDropped(ObserveTyped);
        Emit("enable", "");
    }

    public override void OnDisabled() =>
        Emit("disable", FormattableString.Invariant($"{typedCount},{virtualCount}"));

    public override void OnItemDropped(ItemDroppedEvent value)
    {
        virtualCount++;
        Observe("virtual", value);
    }

    private void ObserveTyped(ItemDroppedEvent value)
    {
        typedCount++;
        Observe("typed", value);
    }

    private void Observe(string route, ItemDroppedEvent value) =>
        Emit(route, FormattableString.Invariant(
            $"{value.ConnectionId},{value.NetId},{value.PlayerId},{value.PlayerIncarnation},{value.Serial},{(int)value.ItemType},{value.PickupNetId},{(int)value.Reason}"));

    private void Emit(string stage, string payload)
    {
        if (Environment.CurrentManagedThreadId != ownerThread)
            throw new InvalidOperationException("Drop changed the managed owner thread.");
        Console.WriteLine(FormattableString.Invariant($"SLFORGE_DROP_WITNESS:{instance:N}:{Id}:{stage}:{payload}"));
    }
}

public sealed class DropWitness : DropWitnessBase { }
