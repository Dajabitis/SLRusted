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

internal enum FirearmChange { StoredAmmo, Chambered, Cocked, BoltLocked, MagazineInserted, Flashlight, Attachments, Reload }

/// <summary>What a firearm is like with its attachments. Chambers, bolts and magazines are only told of
/// ordinary automatic firearms.</summary>
public readonly record struct FirearmDetails(ItemTypeId? AmmoType, int MaxAmmo, int MaxChambered, bool HasOpenBolt,
    bool IsBoltLocked, bool HasMagazine, bool IsReloading, bool IsUnloading, bool IsFlashlightOn, float Weight, float Length,
    FirearmHitreg? Hitreg)
{
    internal static FirearmDetails From(int[] raw) => new(raw[0] < 0 ? null : (ItemTypeId)raw[0], raw[1], raw[2], raw[3] != 0,
        raw[4] != 0, raw[5] != 0, raw[6] != 0, raw[7] != 0, raw[8] != 0,
        BitConverter.Int32BitsToSingle(raw[9]), BitConverter.Int32BitsToSingle(raw[10]),
        raw.Length < 14 ? null : new(BitConverter.Int32BitsToSingle(raw[11]), BitConverter.Int32BitsToSingle(raw[12]), BitConverter.Int32BitsToSingle(raw[13])));
}

/// <summary>What a shot starts from, before attachments.</summary>
public readonly record struct FirearmHitreg(float Damage, float Penetration, float Inaccuracy);

/// <summary>One attachment a type of firearm can have. Its place in the list is its bit in the code.</summary>
public readonly record struct FirearmAttachment(int Name, int Slot, bool IsBlacklisted);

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

    public bool TryReadDetails(out FirearmDetails details)
    {
        int[] raw = Item.IsAssigned ? SlForgeGame.ReadFirearmDetails(Owner.Handle, Serial) : [];
        details = raw.Length == 0 ? default : FirearmDetails.From(raw);
        return raw.Length != 0;
    }

    /// <summary>The attachments this type of firearm can have; empty for anything else.</summary>
    public static IReadOnlyList<FirearmAttachment> AttachmentsOf(ItemTypeId type) =>
        [.. SlForgeGame.ReadAttachmentTable(type).Chunk(3).Select(raw => new FirearmAttachment(raw[0], raw[1], raw[2] != 0))];

    /// <summary>Rounds in the magazine, tube or cylinder, held or not. It may be more than fits.</summary>
    public bool TrySetStoredAmmo(int rounds) => Change(FirearmChange.StoredAmmo, rounds);
    public bool TrySetChambered(int rounds) => Change(FirearmChange.Chambered, rounds);
    public bool TrySetCocked(bool isCocked) => Change(FirearmChange.Cocked, isCocked ? 1 : 0);
    public bool TrySetBoltLocked(bool isLocked) => Change(FirearmChange.BoltLocked, isLocked ? 1 : 0);
    /// <summary>Puts an empty magazine in, or takes it out and gives its rounds back.</summary>
    public bool TrySetMagazine(bool isInserted) => Change(FirearmChange.MagazineInserted, isInserted ? 1 : 0);
    public bool TrySetFlashlight(bool isOn) => Change(FirearmChange.Flashlight, isOn ? 1 : 0);
    /// <summary>Held or not. The server makes the code valid first.</summary>
    public bool TryChangeAttachments(uint code) => Change(FirearmChange.Attachments, unchecked((int)code));
    /// <summary>For the firearm in hand. Plugins are not asked about it.</summary>
    public bool TryReload() => Change(FirearmChange.Reload, 0);
    /// <summary>For the firearm in hand. Plugins are not asked about it.</summary>
    public bool TryUnload() => Change(FirearmChange.Reload, 1);

    private bool Change(FirearmChange what, int value) => Item.IsAssigned && SlForgeGame.ChangeFirearm(Owner.Handle, Serial, what, value);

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
