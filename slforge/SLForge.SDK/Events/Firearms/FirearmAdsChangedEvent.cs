namespace SLForge.SDK.Events;

/// <summary>A committed aim-state edge for the active owned firearm and the given player life.
/// Holstering, dropping or replacing equipment does not synthesize an aim-state edge.</summary>
public sealed record FirearmAdsChangedEvent
{
    public PlayerIncarnationIdentity Player { get; }
    public ushort Serial { get; }
    public int ItemType { get; }
    public bool Aimed { get; }

    internal FirearmAdsChangedEvent(PlayerIncarnationIdentity player, ushort serial, int itemType, bool aimed)
    {
        Player = player;
        Serial = serial;
        ItemType = itemType;
        Aimed = aimed;
    }
}
