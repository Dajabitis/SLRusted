using System.Collections.ObjectModel;

namespace SLForge.SDK.Features.Items;

/// <summary>Type at capture time and an owner-scoped serial view for operations in the current owner phase.</summary>
public readonly record struct InventorySlot(Item Item, ItemTypeId Type)
{
    public ushort Serial => Item.Serial;
    public ItemCategory Category => Type.GetCategory();
}

/// <summary>One copied inventory read excluding reserve ammo. Captured item serials may be reused.</summary>
public sealed class InventorySnapshot : ReadOnlyCollection<InventorySlot>
{
    internal InventorySnapshot(InventorySlot[] slots) : base(slots) { }

    public bool TryGetBySerial(ushort serial, out InventorySlot slot)
    {
        for (int i = 0; i < Count; i++)
        {
            if (this[i].Serial != serial)
                continue;

            slot = this[i];
            return true;
        }

        slot = default;
        return false;
    }

    /// <summary>First matching slot in inventory order. Uses only the captured stock types.</summary>
    public bool TryGetByCategory(ItemCategory category, out InventorySlot slot)
    {
        for (int i = 0; i < Count; i++)
        {
            if (this[i].Category != category) continue;
            slot = this[i];
            return true;
        }

        slot = default;
        return false;
    }

    public int CountOf(ItemTypeId type)
    {
        int count = 0;
        for (int i = 0; i < Count; i++)
            if (this[i].Type == type)
                count++;

        return count;
    }

    /// <summary>Find the first matching item at capture time. Its live operations can still fail.</summary>
    public bool TryGetItem(ItemTypeId type, out Item item)
    {
        for (int i = 0; i < Count; i++)
        {
            if (this[i].Type != type)
                continue;

            item = this[i].Item;
            return true;
        }

        item = default;
        return false;
    }
}
