namespace SLForge.SDK;

/// <summary>A copied firearm state. Serial is not a permanent item identity. No magazine writes or invented firing commands.</summary>
public readonly record struct FirearmSnapshot(ushort Serial, ItemTypeId Type, int MagazineAmmo,
    int ChamberedAmmo, bool IsCocked, bool IsBusy, bool IsEquipped, bool IsPersonal, uint AttachmentCode)
{
    internal static FirearmSnapshot From(ushort serial, FirearmStateNativeV1 raw) => new(serial,
        (ItemTypeId)raw.ItemType, raw.Magazine, raw.Chambered, raw.Cocked != 0, raw.Busy != 0,
        raw.Equipped != 0, raw.Personal != 0, raw.AttachmentCode);
}

public static class Firearms
{
    /// <summary>For the currently held, non-busy weapon. Returns validated code, not necessarily the requested code.</summary>
    public static bool TrySetAttachments(Player player,ushort serial,uint requested,out uint actual)
        => SlForgeGame.SetAttachments(player.Handle,serial,requested,out actual);
}
