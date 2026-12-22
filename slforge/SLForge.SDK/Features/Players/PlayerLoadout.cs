namespace SLForge.SDK.Features.Players;

/// <summary>State and inventory read consecutively in one owner command. Captured serials may be reused in later callbacks.</summary>
public sealed class PlayerLoadout
{
    public PlayerStateSnapshot State { get; }
    public RoleSnapshot Role => State.Role;
    public InventorySnapshot Inventory { get; }
    public InventorySlot? CurrentItem { get; }

    private PlayerLoadout(PlayerStateSnapshot state, InventorySnapshot inventory, InventorySlot? current)
    {
        State = state;
        Inventory = inventory;
        CurrentItem = current;
    }

    internal static PlayerLoadout? Capture(Player player)
    {
        if (!player.TryReadState(out var state)) return null;

        InventorySnapshot inventory;
        try { inventory = player.Inventory.Capture(); }
        catch (GameEntityUnavailableException) { return null; }

        if (state.CurrentItemSerial is not ushort serial)
            return new PlayerLoadout(state, inventory, null);

        return inventory.TryGetBySerial(serial, out var slot)
            ? new PlayerLoadout(state, inventory, slot)
            : null;
    }
}
