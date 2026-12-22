namespace SLForge.SDK.Features.Items;

/// <summary>
/// A carried item identity. Removing and reinserting a serial creates a new generation.
/// </summary>
public readonly struct Item : IEquatable<Item>
{
    public Player Owner { get; }
    public ushort Serial { get; }
    public ulong Generation { get; }

    internal Item(Player owner, InventoryEntry entry)
    {
        Owner = owner;
        Serial = checked((ushort)entry.Serial);
        Generation = entry.Generation;
    }

    internal bool IsAssigned => Serial != 0 && Generation != 0 && Owner.Handle.IsAssigned;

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
                if (candidate.Serial == Serial && candidate.Generation == Generation)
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
            try { return Owner.Inventory.CurrentSerial == Serial && Exists; }
            catch (GameEntityUnavailableException) { return false; }
        }
    }

    /// <summary>Views this item as a firearm. Validity is checked by the firearm reads themselves.</summary>
    public Firearm AsFirearm() => new(this);

    public bool TryAsFirearm(out Firearm firearm)
        => TryAsFirearm(out firearm, out _);

    /// <summary>Returns the current firearm state from the same host read that verifies this serial.</summary>
    public bool TryAsFirearm(out Firearm firearm, out FirearmSnapshot state)
    {
        var candidate = AsFirearm();
        if (candidate.TryRead(out state))
        {
            firearm = candidate;
            return true;
        }
        firearm = default;
        return false;
    }

    /// <summary>Selects this exact serial. Serial zero in the low-level API means holster; an Item never has serial zero.</summary>
    public bool TrySelect() => IsAssigned && SlForgeGame.SelectItem(Owner.Handle, Serial, Generation);

    public void Select()
    {
        if (!TrySelect())
            throw new GameEntityUnavailableException($"Item serial {Serial} cannot be selected for this player");
    }

    /// <summary>Drops this serial from its current owner through normal gameplay. This is not deletion.</summary>
    public bool TryDrop() => IsAssigned && SlForgeGame.PlayerDropItem(Owner.Handle, Serial, Generation);

    /// <summary>Drops the item, or throws if the game rejects the operation.</summary>
    public void Drop()
    {
        if (!TryDrop())
            throw new GameEntityUnavailableException($"Item serial {Serial} cannot be dropped for this player");
    }

    public bool Equals(Item other) => Owner.Handle.Equals(other.Owner.Handle) && Serial == other.Serial &&
        Generation == other.Generation;
    public override bool Equals(object? obj) => obj is Item other && Equals(other);
    public override int GetHashCode() => HashCode.Combine(Owner.Handle, Serial, Generation);
    public static bool operator ==(Item left, Item right) => left.Equals(right);
    public static bool operator !=(Item left, Item right) => !left.Equals(right);
    public override string ToString() => $"Item serial {Serial} of player {Owner.PlayerId}";
}
