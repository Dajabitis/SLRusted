using System;
using System.IO;
using System.Linq;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

/// Validate a medical supply point at a real facility entrance before opening it.
public sealed class WorldInteraction : Plugin
{
    public override void OnEnabled() => OnServerReady(CheckSupplyPoint);

    void CheckSupplyPoint()
    {
        var door = Map.Doors.First(d => d.HasRoom);
        if (!door.TryGetRoom(out var room) || !Map.Rooms.Contains(room) || !room.Doors.Contains(door))
            throw new InvalidOperationException("The selected entrance is no longer in this facility.");

        var existing = Map.Pickups.First();
        var supply = Map.SpawnPickup(ItemTypeId.Medkit, door.Position);
        try
        {
            if (!Map.Pickups.Any(p => p == supply && p.Type == ItemTypeId.Medkit))
                throw new InvalidOperationException("The supply pickup was not registered.");
        }
        finally
        {
            supply.Destroy(); // Never delete someone else's pickup.
        }
        var remaining = Map.Pickups;
        if (remaining.Contains(supply) || !remaining.Contains(existing))
            throw new InvalidOperationException("Unexpected pickup state after cleanup.");

        Directory.CreateDirectory(DataDirectory!);
        File.WriteAllText(Path.Combine(DataDirectory!, "world.txt"), "verified");
    }

    public override void OnDisabled() { }
}
