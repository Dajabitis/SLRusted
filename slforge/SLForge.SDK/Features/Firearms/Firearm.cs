namespace SLForge.SDK.Features.Items;

/// <summary>A copied firearm state.</summary>
public readonly record struct FirearmSnapshot(ushort Serial, ItemTypeId Type, int MagazineAmmo,
    int ChamberedAmmo, bool IsCocked, bool IsBusy, bool IsEquipped, bool IsPersonal, uint AttachmentCode)
{
    /// <summary>Rounds in the weapon, excluding the player's reserve ammo.</summary>
    public int LoadedRounds => checked(MagazineAmmo + ChamberedAmmo);
    public bool IsEmpty => MagazineAmmo == 0 && ChamberedAmmo == 0;

    internal static FirearmSnapshot From(ushort serial, FirearmStateNative raw) => new(serial,
        (ItemTypeId)raw.ItemType, raw.Magazine, raw.Chambered, raw.Cocked != 0, raw.Busy != 0,
        raw.Equipped != 0, raw.Personal != 0, raw.AttachmentCode);
}

/// <summary>
/// A firearm view of one carried item insertion.
/// </summary>
public readonly struct Firearm : IEquatable<Firearm>
{
    public Player Owner => Item.Owner;
    public ushort Serial => Item.Serial;
    public ulong Generation => Item.Generation;
    public Item Item { get; }

    internal Firearm(Item item) => Item = item;

    /// <summary>Captures the firearm state in one host read; unassigned views return false without a host call.</summary>
    public bool TryRead(out FirearmSnapshot snapshot)
    {
        if (Item.IsAssigned) return SlForgeGame.TryFirearm(Owner.Handle, Serial, Generation, out snapshot);
        snapshot = default;
        return false;
    }

    /// <summary>Captures the firearm state; throws when this serial is not a held firearm.</summary>
    public FirearmSnapshot Read() => TryRead(out var snapshot) ? snapshot
        : throw new GameEntityUnavailableException($"Item serial {Serial} is not a firearm held by this player");

    public bool TrySelect() => Item.TrySelect();

    public void Select()
    {
        if (!TrySelect())
            throw new GameEntityUnavailableException($"Firearm serial {Serial} cannot be selected for this player");
    }

    public bool Exists => TryRead(out _);
    public ItemTypeId Type => Read().Type;
    public int MagazineAmmo => Read().MagazineAmmo;
    public int LoadedRounds => Read().LoadedRounds;
    public int ChamberedAmmo => Read().ChamberedAmmo;
    public bool IsCocked => Read().IsCocked;
    public bool IsBusy => Read().IsBusy;
    public bool IsEquipped => Read().IsEquipped;
    public bool IsPersonal => Read().IsPersonal;
    public uint AttachmentCode => Read().AttachmentCode;

    /// <summary>Sets rounds in the installed magazine of an idle stock automatic firearm.</summary>
    public bool TrySetAmmo(int rounds) => Item.IsAssigned &&
        SlForgeGame.SetMagazine(Owner.Handle, Serial, Generation, rounds);

    /// <summary>For the currently held, non-busy weapon. Returns validated code, not necessarily the requested code.</summary>
    public bool TrySetAttachments(uint requested, out uint actual)
    {
        if (Item.IsAssigned) return SlForgeGame.SetAttachments(Owner.Handle, Serial, Generation, requested, out actual);
        actual = 0;
        return false;
    }

    /// <summary>Sets attachments; returns the host-validated code and throws when rejected.</summary>
    public uint SetAttachments(uint requested)
    {
        if (!TrySetAttachments(requested, out var actual))
            throw new GameEntityUnavailableException($"Item serial {Serial} is not a firearm that accepts attachments");
        return actual;
    }

    public bool Equals(Firearm other) => Item.Equals(other.Item);
    public override bool Equals(object? obj) => obj is Firearm other && Equals(other);
    public override int GetHashCode() => Item.GetHashCode();
    public static bool operator ==(Firearm left, Firearm right) => left.Equals(right);
    public static bool operator !=(Firearm left, Firearm right) => !left.Equals(right);
    public override string ToString() => $"Firearm serial {Serial} of player {Owner.PlayerId}";
}
