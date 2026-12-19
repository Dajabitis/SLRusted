using SLForge.SDK.Events;

internal static unsafe partial class Program
{
    private static void EventKindSubscriptionContractTests()
    {
        var eventKindValues = Enum.GetValues<EventKind>();
        var missing = eventKindValues.Where(static kind => !HasTypedSubscription(kind)).ToArray();
        Check(eventKindValues.Length == 77
            && eventKindValues.Select((kind, index) => (int)kind == index + 1).All(static ok => ok)
            && missing.Length == 0,
            $"event kind registry complete and sequential; missing subscription paths: {string.Join(", ", missing)}");
    }

    private static bool HasTypedSubscription(EventKind kind) => kind switch
    {
        EventKind.ItemUseStarted => HasGroupedSubscription<ItemUseSubscriptions, ItemUseStartedEvent>(
            kind, nameof(IPluginEvents.ItemUse), nameof(ItemUseSubscriptions.Started)),
        EventKind.ItemUseActivated => HasGroupedSubscription<ItemUseSubscriptions, ItemUseActivatedEvent>(
            kind, nameof(IPluginEvents.ItemUse), nameof(ItemUseSubscriptions.Activated)),
        EventKind.ItemUseCompleted => HasGroupedSubscription<ItemUseSubscriptions, ItemUseCompletedEvent>(
            kind, nameof(IPluginEvents.ItemUse), nameof(ItemUseSubscriptions.Completed)),
        EventKind.ItemUseCancelled => HasGroupedSubscription<ItemUseSubscriptions, ItemUseCancelledEvent>(
            kind, nameof(IPluginEvents.ItemUse), nameof(ItemUseSubscriptions.Cancelled)),
        EventKind.ReloadStarted => HasGroupedSubscription<ReloadSubscriptions, ReloadStartedEvent>(
            kind, nameof(IPluginEvents.Reload), nameof(ReloadSubscriptions.Started)),
        EventKind.ReloadCompleted => HasGroupedSubscription<ReloadSubscriptions, ReloadCompletedEvent>(
            kind, nameof(IPluginEvents.Reload), nameof(ReloadSubscriptions.Completed)),
        EventKind.ReloadCancelled => HasGroupedSubscription<ReloadSubscriptions, ReloadCancelledEvent>(
            kind, nameof(IPluginEvents.Reload), nameof(ReloadSubscriptions.Cancelled)),
        _ => typeof(IPluginEvents).GetMethod(kind.ToString()) is not null,
    };

    private static bool HasGroupedSubscription<TGroup, TEvent>(EventKind kind, string groupName, string memberName)
    {
        var eventsType = typeof(IPluginEvents);
        var group = eventsType.GetProperty(groupName);
        if (group?.PropertyType != typeof(TGroup) || group.CanWrite || group.GetIndexParameters().Length != 0
            || group.GetMethod is not { IsPublic: true, IsStatic: false }
            || eventsType.GetMethod(kind.ToString()) is not null)
            return false;

        var member = typeof(TGroup).GetMethod(memberName, [typeof(Action<TEvent>), typeof(int)]);
        if (member is null || member.DeclaringType != typeof(TGroup) || member.IsStatic
            || member.ReturnType != typeof(IDisposable))
            return false;

        var parameters = member.GetParameters();
        return parameters[0] is { Name: "handler", IsOptional: false }
            && parameters[1] is { Name: "priority", IsOptional: true, HasDefaultValue: true, DefaultValue: 0 };
    }
}
