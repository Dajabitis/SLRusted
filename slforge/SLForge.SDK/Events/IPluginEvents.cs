namespace SLForge.SDK.Events;

/// <summary>Domain-specific subscriptions owned by one plugin generation.</summary>
/// <remarks>Higher priority runs first. Equal priorities preserve registration order. Dispose an individual token to unsubscribe early.</remarks>
public interface IPluginEvents
{
    PlayerSubscriptions Player { get; }
    InventorySubscriptions Inventory { get; }
    FirearmSubscriptions Firearm { get; }
    ServerSubscriptions Server { get; }
    FacilitySubscriptions Facility { get; }
    ScpSubscriptions Scp { get; }
    CommunicationSubscriptions Communication { get; }
    EffectSubscriptions Effect { get; }
}
