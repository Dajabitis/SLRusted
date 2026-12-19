using System;
using SLForge.SDK.Events;

namespace SLForge.Compatibility.LegacyItemUse;

/// <summary>Source migration helpers. Not part of the default SDK.</summary>
public static class ItemUseLegacyExtensions
{
    public static IDisposable ItemUseStarted(this IPluginEvents events, Action<ItemUseStartedEvent> handler, int priority = 0) =>
        events.ItemUse.Started(handler, priority);

    public static IDisposable ItemUseActivated(this IPluginEvents events, Action<ItemUseActivatedEvent> handler, int priority = 0) =>
        events.ItemUse.Activated(handler, priority);

    public static IDisposable ItemUseCompleted(this IPluginEvents events, Action<ItemUseCompletedEvent> handler, int priority = 0) =>
        events.ItemUse.Completed(handler, priority);

    public static IDisposable ItemUseCancelled(this IPluginEvents events, Action<ItemUseCancelledEvent> handler, int priority = 0) =>
        events.ItemUse.Cancelled(handler, priority);
}
