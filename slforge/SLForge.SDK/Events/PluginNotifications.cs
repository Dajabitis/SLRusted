namespace SLForge.SDK.Events;

/// <summary>An SDK-declared informational event. Its identity does not depend on the payload type.</summary>
public sealed class PluginNotification<T>
{
    internal int Slot { get; }
    internal bool PublishesInterest { get; }

    internal PluginNotification(int slot, bool publishesInterest)
    {
        Slot = slot;
        PublishesInterest = publishesInterest;
    }
}

/// <summary>The SDK catalog of typed informational notifications.</summary>
public static class PluginNotifications
{
    private static int nextSlot;

    /// <summary>Observes a newly registered connection.</summary>
    public static PluginNotification<ConnectionEvent> ConnectionOpened { get; } = Declare<ConnectionEvent>(publishesInterest: false);

    /// <summary>Observes the removal of a registered connection.</summary>
    public static PluginNotification<ConnectionEvent> ConnectionClosed { get; } = Declare<ConnectionEvent>(publishesInterest: false);

    /// <summary>Observes a committed firearm shot.</summary>
    public static PluginNotification<ShotFiredEvent> ShotFired { get; } = Declare<ShotFiredEvent>();

    // Local to the SDK process; never expose or serialize these indices as wire IDs.
    internal static int SlotCount => Volatile.Read(ref nextSlot);

    internal static PluginNotification<T> Declare<T>(bool publishesInterest = true) =>
        new(Interlocked.Increment(ref nextSlot) - 1, publishesInterest);
}
