using System.Runtime.InteropServices;

namespace SLForge.SDK;

/// <summary>Copied inventory entry. Serial numbers are not durable item handles.</summary>
public readonly partial struct InventoryEntry
{
    internal InventoryEntry(uint serial, int itemTypeId) => (Serial, ItemTypeId) = (serial, itemTypeId);
    public ItemTypeId Type => (ItemTypeId)ItemTypeId;
}

/// <summary>Copied reserve-ammo entry, not a firearm magazine.</summary>
public readonly partial struct AmmoEntry
{
    internal AmmoEntry(int itemTypeId, uint amount) => (ItemTypeId, Amount) = (itemTypeId, amount);
    public ItemTypeId Type => (ItemTypeId)ItemTypeId;
}

public readonly struct PlayerInventory
{
    public EntityHandle Handle { get; }
    internal PlayerInventory(EntityHandle handle) => Handle = handle;
    /// <summary>Copied items. Empty when Session has no inventory entries for this player.</summary>
    public IReadOnlyList<InventoryEntry> Items => Array.AsReadOnly(SlForgeGame.ReadInventory(Handle));
    public IReadOnlyList<AmmoEntry> Ammo => Array.AsReadOnly(SlForgeGame.ReadAmmo(Handle));
    public ushort? CurrentSerial
    {
        get
        {
            uint serial = SlForgeGame.ReadPlayerState(Handle).CurrentSerial;
            return serial == 0 ? null : (ushort)serial;
        }
    }
    public bool HasItem(ItemTypeId type) => HasItem((int)type);
    /// <summary>Gives one non-ammo item via the native admin grant path.</summary>
    public bool TryGive(ItemTypeId type, out ushort serial) => SlForgeGame.GiveItem(Handle, type, 0, out serial);
    /// <summary>Grants reserve ammo, not magazine rounds.</summary>
    public bool TryGiveAmmo(ItemTypeId type, ushort amount)
    {
        if (amount == 0) throw new ArgumentOutOfRangeException(nameof(amount));
        return SlForgeGame.GiveItem(Handle, type, amount, out _);
    }
    /// <summary>Serial zero requests holstering. Native selection restrictions still apply.</summary>
    public bool TrySelect(ushort serial) => SlForgeGame.SelectItem(Handle, serial);
    /// <summary>Removes the first owned item of this type, not a specified serial or reserve ammo.</summary>
    public bool TryRemoveFirst(ItemTypeId type) => SlForgeGame.RemoveFirstItem(Handle, type);
    public bool TryClear() => SlForgeGame.Strip(Handle);
    public bool TryReadFirearm(ushort serial, out FirearmSnapshot state) => SlForgeGame.TryFirearm(Handle, serial, out state);
    public bool HasItem(int itemTypeId) => Items.Any(item => item.ItemTypeId == itemTypeId);
    public bool TryGetItem(ushort serial, out InventoryEntry entry)
    {
        foreach (var candidate in Items)
            if (candidate.Serial == serial) { entry = candidate; return true; }
        entry = default;
        return false;
    }
}
