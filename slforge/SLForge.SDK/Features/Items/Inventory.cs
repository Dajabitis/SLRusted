using System.Runtime.InteropServices;

namespace SLForge.SDK.Features.Items;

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

/// <summary>
/// A player-generation-scoped inventory serial, not a durable item instance handle.
/// A serial may be reused even for the same owner generation; do not retain this view across callbacks.
/// </summary>
public readonly struct Item : IEquatable<Item>
{
    public Player Owner { get; }
    public ushort Serial { get; }

    internal Item(Player owner, ushort serial)
    {
        Owner = owner;
        Serial = serial;
    }

    private bool IsAssigned => Serial != 0 && Owner.Handle.IsAssigned;

    /// <summary>Captures the current copied entry for this serial, if the owner still holds it.
    /// False when the owner is gone or this view is unassigned; context/thread errors still throw for assigned views.</summary>
    public bool TryReadSnapshot(out InventoryEntry entry)
    {
        if (!IsAssigned)
        {
            entry = default;
            return false;
        }
        try
        {
            foreach (var candidate in SlForgeGame.ReadInventory(Owner.Handle))
            {
                if (candidate.Serial == Serial)
                {
                    entry = candidate;
                    return true;
                }
            }
        }
        catch (GameEntityUnavailableException) { }
        entry = default;
        return false;
    }

    /// <summary>Captures the current copied entry; throws when the owner no longer holds this serial.</summary>
    public InventoryEntry ReadSnapshot() => TryReadSnapshot(out var entry) ? entry
        : throw new GameEntityUnavailableException($"Player {Owner.PlayerId} no longer holds item serial {Serial}");

    public bool Exists => TryReadSnapshot(out _);
    public ItemTypeId Type => ReadSnapshot().Type;
    public bool IsCurrent
    {
        get
        {
            if (!IsAssigned) return false;
            try { return Owner.Inventory.CurrentSerial == Serial; }
            catch (GameEntityUnavailableException) { return false; }
        }
    }

    /// <summary>Views this item as a firearm. Validity is checked by the firearm reads themselves.</summary>
    public Firearm AsFirearm() => new(Owner, Serial);

    public bool TryAsFirearm(out Firearm firearm)
    {
        var candidate = AsFirearm();
        if (candidate.TryRead(out _))
        {
            firearm = candidate;
            return true;
        }
        firearm = default;
        return false;
    }

    /// <summary>Selects this exact serial. Serial zero in the low-level API means holster; an Item never has serial zero.</summary>
    public bool TrySelect() => IsAssigned && Owner.Inventory.TrySelect(Serial);

    public void Select()
    {
        if (!TrySelect())
            throw new GameEntityUnavailableException($"Item serial {Serial} cannot be selected for this player");
    }

    /// <summary>Drops this serial from its current owner through normal gameplay. This is not deletion.</summary>
    public bool TryDrop() => IsAssigned && Owner.Inventory.TryDrop(Serial);

    /// <summary>Drops the item, or throws if the game rejects the operation.</summary>
    public void Drop()
    {
        if (!TryDrop())
            throw new GameEntityUnavailableException($"Item serial {Serial} cannot be dropped for this player");
    }

    public bool Equals(Item other) => Owner.Handle.Equals(other.Owner.Handle) && Serial == other.Serial;
    public override bool Equals(object? obj) => obj is Item other && Equals(other);
    public override int GetHashCode() => HashCode.Combine(Owner.Handle, Serial);
    public static bool operator ==(Item left, Item right) => left.Equals(right);
    public static bool operator !=(Item left, Item right) => !left.Equals(right);
    public override string ToString() => $"Item serial {Serial} of player {Owner.PlayerId}";
}

/// <summary>Handle-backed view of one player's inventory.</summary>
public readonly partial struct Inventory : IEquatable<Inventory>
{
    readonly Player? carriedOwner;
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
                items[i] = new Item(owner, checked((ushort)entries[i].Serial));
            return Array.AsReadOnly(items);
        }
    }

    /// <summary>Copied entries as reported by the host at call time.</summary>
    public IReadOnlyList<InventoryEntry> Snapshots => Array.AsReadOnly(SlForgeGame.ReadInventory(Handle));

    public IReadOnlyList<AmmoEntry> Ammo => Array.AsReadOnly(SlForgeGame.ReadAmmo(Handle));

    public ushort? CurrentSerial
    {
        get
        {
            uint serial = SlForgeGame.ReadPlayerState(Handle).CurrentSerial;
            return serial == 0 ? null : (ushort)serial;
        }
    }

    public bool TryGetCurrentItem(out Item item)
    {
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
                    item = new Item(owner, serial);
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
                    item = new Item(owner, checked((ushort)entry.Serial));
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
        return new Item(Owner, serial);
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
            var candidate = new Firearm(Owner, serial);
            if (candidate.TryRead(out _))
            {
                firearm = candidate;
                return true;
            }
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
