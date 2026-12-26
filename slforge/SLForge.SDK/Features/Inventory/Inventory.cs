using System.Runtime.InteropServices;

namespace SLForge.SDK.Features.Items;

/// <summary>Copied inventory entry identified by the serial and its insertion generation.</summary>
public readonly partial struct InventoryEntry
{
    internal InventoryEntry(uint serial, int itemTypeId, ulong generation) =>
        (Serial, ItemTypeId, Generation) = (serial, itemTypeId, generation);
    public ItemTypeId Type => (ItemTypeId)ItemTypeId;
}

/// <summary>Copied reserve-ammo entry, not a firearm magazine.</summary>
public readonly partial struct AmmoEntry
{
    internal AmmoEntry(int itemTypeId, uint amount) => (ItemTypeId, Amount) = (itemTypeId, amount);
    public ItemTypeId Type => (ItemTypeId)ItemTypeId;
}

/// <summary>Handle-backed view of one player's inventory.</summary>
public readonly partial struct Inventory : IEquatable<Inventory>
{
    private readonly Player? carriedOwner;
    public EntityHandle Handle { get; }
    internal Inventory(EntityHandle handle) => Handle = handle;
    internal Inventory(Player owner)
    {
        carriedOwner = owner;
        Handle = owner.Handle;
    }

    private Player Owner => carriedOwner ?? (global::SLForge.SDK.Features.Players.Players.TryGet(Handle, out var player)
        ? player : throw new GameEntityUnavailableException($"Player handle {Handle} is unavailable"));

    /// <summary>Live item facades for the copied entries. Serials are captured now; re-read to refresh.</summary>
    public IReadOnlyList<Item> Items
    {
        get
        {
            var owner = Owner;
            var entries = SlForgeGame.ReadInventory(Handle);
            var items = new Item[entries.Length];
            for (int i = 0; i < entries.Length; i++)
                items[i] = new Item(owner, entries[i]);
            return Array.AsReadOnly(items);
        }
    }

    /// <summary>Copied entries as reported by the host at call time.</summary>
    public IReadOnlyList<InventoryEntry> Snapshots => Array.AsReadOnly(SlForgeGame.ReadInventory(Handle));

    /// <summary>Captures stock item types and their current owner-scoped serials in one inventory read.</summary>
    public InventorySnapshot Capture()
    {
        Player owner = Owner;
        var entries = SlForgeGame.ReadInventory(Handle);
        var slots = new InventorySlot[entries.Length];
        for (int i = 0; i < entries.Length; i++)
            slots[i] = new InventorySlot(new Item(owner, entries[i]), entries[i].Type);
        return new InventorySnapshot(slots);
    }

    public IReadOnlyList<AmmoEntry> Ammo => Array.AsReadOnly(SlForgeGame.ReadAmmo(Handle));

    public ushort? CurrentSerial
    {
        get
        {
            uint serial = SlForgeGame.ReadPlayerState(Handle).CurrentSerial;
            return serial == 0 ? null : (ushort)serial;
        }
    }

    /// <summary>False when nothing is held or this view is unassigned or stale; context/thread errors still throw for assigned views.</summary>
    public bool TryGetCurrentItem(out Item item)
    {
        item = default;
        if (!Handle.IsAssigned) return false;
        ushort? serial;
        try { serial = CurrentSerial; }
        catch (GameEntityUnavailableException) { item = default; return false; }
        if (serial is null)
        {
            item = default;
            return false;
        }
        return TryGetItem(serial.Value, out item);
    }

    /// <summary>The currently held item, or null when nothing is held.</summary>
    public Item? CurrentItem => TryGetCurrentItem(out var item) ? item : null;

    /// <summary>Reads the selected serial and its firearm state; false for holstered or non-firearm items.</summary>
    public bool TryGetCurrentFirearm(out Firearm firearm, out FirearmSnapshot state)
    {
        firearm = default;
        state = default;
        if (!Handle.IsAssigned) return false;
        try
        {
            return CurrentSerial is ushort serial && TryGetItem(serial, out var item) &&
                item.TryAsFirearm(out firearm, out state);
        }
        catch (GameEntityUnavailableException) { return false; }
    }

    public bool HasItem(ItemTypeId type) => HasItem((int)type);

    /// <summary>False when the player is gone; context/thread errors still throw.</summary>
    public bool HasItem(int itemTypeId)
    {
        try { return Snapshots.Any(item => item.ItemTypeId == itemTypeId); }
        catch (GameEntityUnavailableException) { return false; }
    }

    public bool TryGetItem(ushort serial, out Item item)
    {
        item = default;
        if (serial == 0 || !Handle.IsAssigned) return false;
        try
        {
            var owner = Owner;
            foreach (var entry in SlForgeGame.ReadInventory(Handle))
            {
                if (entry.Serial == serial)
                {
                    item = new Item(owner, entry);
                    return true;
                }
            }
        }
        catch (GameEntityUnavailableException) { }
        return false;
    }

    public Item GetItem(ushort serial) => TryGetItem(serial, out var item) ? item
        : throw new GameEntityUnavailableException($"Player {Handle} does not hold item serial {serial}");

    /// <summary>First held item of the given type, if any. False when the player is gone.</summary>
    public bool TryGetItem(ItemTypeId type, out Item item)
    {
        try
        {
            var owner = Owner;
            foreach (var entry in SlForgeGame.ReadInventory(Handle))
            {
                if (entry.Type == type)
                {
                    item = new Item(owner, entry);
                    return true;
                }
            }
        }
        catch (GameEntityUnavailableException) { }
        item = default;
        return false;
    }

    /// <summary>Gives one non-ammo item via the native admin grant path.</summary>
    public bool TryGive(ItemTypeId type, out ushort serial) => SlForgeGame.GiveItem(Handle, type, 0, out serial);

    /// <summary>Gives a non-ammo item and returns its live handle. Rejection throws.</summary>
    public Item Add(ItemTypeId type) => Give(type);

    /// <summary>Gives one item and returns its handle; throws when rejected.</summary>
    public Item Give(ItemTypeId type)
    {
        if (!TryGive(type, out var serial))
            throw new GameEntityUnavailableException($"Item {(int)type} cannot be given to this player");
        return GetItem(serial);
    }

    /// <summary>Grants reserve ammo, not magazine rounds.</summary>
    public bool TryGiveAmmo(ItemTypeId type, ushort amount)
    {
        if (amount == 0) throw new ArgumentOutOfRangeException(nameof(amount));
        return SlForgeGame.GiveItem(Handle, type, amount, out _);
    }

    public void GiveAmmo(ItemTypeId type, ushort amount)
    {
        if (!TryGiveAmmo(type, amount))
            throw new GameEntityUnavailableException($"Reserve ammo {(int)type} cannot be given to this player");
    }

    /// <summary>Reserve amount for an ammo type (0 when none is reported).</summary>
    public bool TryGetAmmo(ItemTypeId type, out uint amount)
    {
        try
        {
            foreach (var entry in Ammo)
            {
                if (entry.Type == type)
                {
                    amount = entry.Amount;
                    return true;
                }
            }
        }
        catch (GameEntityUnavailableException) { }
        amount = 0;
        return false;
    }

    public uint GetAmmo(ItemTypeId type) => TryGetAmmo(type, out var amount) ? amount : 0;

    /// <summary>Sets the exact reserve amount, including zero. Increasing it above the applicable limit fails.</summary>
    public bool TrySetAmmo(ItemTypeId type, ushort amount) => SlForgeGame.SetReserveAmmo(Handle, type, amount);

    public void SetAmmo(ItemTypeId type, ushort amount)
    {
        if (!TrySetAmmo(type, amount))
            throw new GameEntityUnavailableException($"Reserve ammo {(int)type} cannot be set to {amount}");
    }

    /// <summary>Serial zero requests holstering. Native selection restrictions still apply.</summary>
    public bool TrySelect(ushort serial) => SlForgeGame.SelectItem(Handle, serial);

    public void Select(ushort serial)
    {
        if (!TrySelect(serial))
            throw new GameEntityUnavailableException($"Item serial {serial} cannot be selected for this player");
    }

    /// <summary>Removes the first owned item of this type, not a specified serial or reserve ammo.</summary>
    public bool TryRemoveFirst(ItemTypeId type) => SlForgeGame.RemoveFirstItem(Handle, type);

    public void RemoveFirst(ItemTypeId type)
    {
        if (!TryRemoveFirst(type))
            throw new GameEntityUnavailableException($"Player does not hold an item of type {(int)type} to remove");
    }

    /// <summary>Drops a carried item by serial through the client drop path (jar/primed side effects included).</summary>
    public bool TryRemove(ushort serial) => SlForgeGame.RemoveItem(Handle, serial);
    /// <summary>Replaces what is in a bag of SCP-330: one to six ids of the game's <c>CandyKindID</c>.</summary>
    public bool TrySetCandies(ushort serial, ReadOnlySpan<byte> candies) => SlForgeGame.SetCandies(Handle, serial, candies);
    /// <summary>The energy of a Micro-HID or the battery of a radio, from 0 to 1. A Jailbird only takes 1,
    /// which makes it new.</summary>
    public bool TrySetEnergy(ushort serial, float energy) => SlForgeGame.SetEnergy(Handle, serial, energy);

    public bool TryReadRadio(ushort serial, out RadioDetails details)
    {
        int[] raw = SlForgeGame.ReadItemDetails(Handle, serial);
        details = raw.Length == 0 ? default : new(raw[0] != 0, raw[1], BitConverter.Int32BitsToSingle(raw[2]));
        return raw.Length != 0;
    }

    public bool TryReadJailbird(ushort serial, out JailbirdDetails details)
    {
        int[] raw = SlForgeGame.ReadItemDetails(Handle, serial);
        details = raw.Length == 0 ? default : new(raw[0], raw[1], raw[2] != 0);
        return raw.Length != 0;
    }
    public bool TryDrop(ushort serial) => SlForgeGame.PlayerDropItem(Handle, serial);

    public void Drop(ushort serial)
    {
        if (!TryDrop(serial))
            throw new GameEntityUnavailableException($"Item serial {serial} cannot be dropped for this player");
    }

    public bool TryClear() => SlForgeGame.Strip(Handle);

    public void Clear()
    {
        if (!TryClear())
            throw new GameEntityUnavailableException("Inventory cannot be cleared for this player");
    }

    /// <summary>Views a held serial as a firearm.</summary>
    public bool TryGetFirearm(ushort serial, out Firearm firearm)
    {
        firearm = default;
        if (serial == 0 || !Handle.IsAssigned) return false;
        try
        {
            return TryGetItem(serial, out var item) && item.TryAsFirearm(out firearm);
        }
        catch (GameEntityUnavailableException) { }
        return false;
    }

    public Firearm GetFirearm(ushort serial) => TryGetFirearm(serial, out var firearm) ? firearm
        : throw new GameEntityUnavailableException($"Item serial {serial} is not a firearm held by this player");

    public Item GetItem(ItemTypeId type) => TryGetItem(type, out var item) ? item
        : throw new GameEntityUnavailableException($"Player {Handle} holds no item of type {(int)type}");

    public bool Equals(Inventory other) => Handle == other.Handle;
    public override bool Equals(object? obj) => obj is Inventory other && Equals(other);
    public override int GetHashCode() => Handle.GetHashCode();
    public static bool operator ==(Inventory left, Inventory right) => left.Handle == right.Handle;
    public static bool operator !=(Inventory left, Inventory right) => left.Handle != right.Handle;
}

/// <param name="IsOn">Whether it is on.</param>
/// <param name="Range">0 is the shortest.</param>
/// <param name="Battery">From 0 to 1.</param>
public readonly record struct RadioDetails(bool IsOn, int Range, float Battery);

/// <param name="Charges">The charges it has made.</param>
/// <param name="Wear">The game's <c>JailbirdWearState</c>.</param>
/// <param name="IsCharging">Whether its owner is charging with it.</param>
public readonly record struct JailbirdDetails(int Charges, int Wear, bool IsCharging);
