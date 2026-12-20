namespace SLForge.SDK.Events;

/// <summary>An SDK-declared informational event. Its identity does not depend on the payload type.</summary>
public sealed class PluginNotification<T>
{
    internal int Slot { get; }
    internal string DiagnosticName { get; }
    internal bool PublishesInterest { get; }

    internal PluginNotification(string diagnosticName, bool publishesInterest = true)
    {
        Slot = PluginNotifications.ReserveSlot();
        DiagnosticName = diagnosticName;
        PublishesInterest = publishesInterest;
    }
}

/// <summary>The SDK catalog of typed informational notifications.</summary>
public static class PluginNotifications
{
    private static readonly object catalogGate = new();
    private static int declaredCount;
    private static bool isSealed;

    /// <summary>Observes a newly registered connection.</summary>
    public static PluginNotification<ConnectionEvent> ConnectionOpened { get; } =
        new(nameof(ConnectionOpened), publishesInterest: false);

    /// <summary>Observes the removal of a registered connection.</summary>
    public static PluginNotification<ConnectionEvent> ConnectionClosed { get; } =
        new(nameof(ConnectionClosed), publishesInterest: false);

    /// <summary>Observes a committed firearm shot.</summary>
    public static PluginNotification<ShotFiredEvent> ShotFired { get; } = new(nameof(ShotFired));

    /// <summary>Observes a committed aim-state change for the equipped firearm.</summary>
    public static PluginNotification<FirearmAdsChangedEvent> FirearmAdsChanged { get; } =
        new(nameof(FirearmAdsChanged), publishesInterest: false);

    /// <summary>Observes a committed increase through the central health setter.</summary>
    public static PluginNotification<PlayerHealedEvent> PlayerHealed { get; } = new(nameof(PlayerHealed));

    /// <summary>Observes a completed pickup transfer. Informational only.</summary>
    public static PluginNotification<ItemPickedUpEvent> ItemPickedUp { get; } = new(nameof(ItemPickedUp));

    /// <summary>Observes a committed inventory drop. Informational only.</summary>
    public static PluginNotification<ItemDroppedEvent> ItemDropped { get; } =
        new(nameof(ItemDropped));

    static PluginNotifications()
    {
        // Require CLR type initialization, including every SDK key above, before the first seal.
    }

    // Declaration and generation construction share this lock; publication and subscription do not.
    // All generations index the same SDK-local slots, which are never wire IDs.
    internal static int SealAndGetCount()
    {
        lock (catalogGate)
        {
            isSealed = true;
            return declaredCount;
        }
    }

    internal static int ReserveSlot()
    {
        lock (catalogGate)
        {
            if (isSealed)
            {
                throw new InvalidOperationException("The notification catalog is sealed; declare all events before creating plugin generations.");
            }

            return declaredCount++;
        }
    }
}
