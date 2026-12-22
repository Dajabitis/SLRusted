using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

namespace Example;

public sealed class InventoryLoadoutPlugin : Plugin
{
    public override void OnEnabled()
    {
        Events.Player.Joined(joined => Report(joined.Player));
        Events.Inventory.ItemPickedUp(pickedUp =>
        {
            var identity = pickedUp.IncarnationIdentity;
            TryPostToOwner(() =>
            {
                if (identity.TryResolve(out var player)) Report(player);
            });
        });
    }

    private void Report(Player player)
    {
        if (!player.TryReadLoadout(out var loadout) || !loadout.Role.IsAlive) return;
        if (loadout.Inventory.TryGetByCategory(ItemCategory.Firearm, out var slot))
            Log.Info($"{player.PlayerId} carries {slot.Type}.");
        if (player.TryGetCurrentFirearm(out _, out var firearm))
            Log.Info($"Selected {firearm.Type}: {firearm.LoadedRounds} rounds loaded.");
    }
}
