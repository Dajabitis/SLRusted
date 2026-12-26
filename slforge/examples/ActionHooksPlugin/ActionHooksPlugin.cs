using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Plugin;

/// <summary>Decides about actions before they happen, and does something once they have.</summary>
public sealed class ActionHooksPlugin : Plugin
{
    public override void OnEnabled()
    {
        // "-ing" is before it happens: refuse or change it. The game may be busy, so only use what the event tells.
        Events.Inventory.DroppingItem(e =>
        {
            if (e.ItemType == ItemTypeId.Coin)
                e.IsAllowed = false;
        });
        Events.Facility.InteractingDoor(e =>
        {
            if (e.TryGetPlayer(out KnownPlayer player) && player.Role == RoleTypeId.Tutorial)
                e.CanOpen = true;
        });

        // "-ed" is after it: nobody has refused it, and the game can be used.
        Events.Player.ReceivedLoadout(e =>
        {
            if (e.Role == RoleTypeId.ClassD && Players.TryGetByNetId(e.PlayerNetId, out Player player))
                player.Inventory.TryGive(ItemTypeId.Coin, out _);
        });
        Events.Scp.Scp173Snapped(e =>
        {
            if (e.TryGetPlayer(out KnownPlayer scp) && e.TryGetTarget(out KnownPlayer victim))
                Log.Info($"{scp.Nickname} snapped the neck of {victim.Nickname}");
        });
    }
}
