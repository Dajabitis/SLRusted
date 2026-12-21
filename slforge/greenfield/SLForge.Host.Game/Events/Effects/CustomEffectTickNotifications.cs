using System.Diagnostics;
using SLForge.Greenfield.Wire;
using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Native;
using SLForge.SDK.Plugin;

namespace SLForge.Host.Game;

public sealed partial class GameNotifications
{
    // Match the subscription state at actual delivery, after synchronous
    // PlayerHealed (including a subscription added/disposed in that callback).
    // No earlier managed/native interest publication may suppress this call.
    internal NotificationStatus CustomEffectTicked(in CustomEffectPostV1 row, ReadOnlySpan<byte> type)
    {
        const string operation = "custom_effect_ticked";
        CustomEffectTickedEvent? payload = null;
        using var active = plugins.EnterCallbacks();
        for (int i = 0, count = active.Count; i < count; i++)
        {
            ActivePlugin<Plugin> item = active[i];
            if (!item.Instance.EventChannels.CustomEffectTickedChannel.HasSubscribers) continue;
            if (payload is null)
            {
                // Both the native span and the roster lease are synchronous.
                // Only an owned SDK value can escape to a plugin/owner queue.
                if (!CustomEffectTickPayload.TryCopy(in row, type, out var value))
                    return NotificationStatus.InvalidInput;
                payload = value.ToEvent();
            }

            long started = Stopwatch.GetTimestamp();
            object? previous = SlForgeNative.SubscriptionTag;
            try
            {
                SlForgeNative.SubscriptionTag = item.Owner;
                item.Instance.EventChannels.CustomEffectTickedChannel.Publish(payload);
            }
            catch (Exception error)
            {
                try { recordFailure(item.Owner.Id, operation, error); }
                catch (Exception) { /* Diagnostics do not control delivery. */ }
            }
            finally
            {
                SlForgeNative.SubscriptionTag = previous;
                try { recordCost(item.Owner.Id, operation, started); }
                catch (Exception) { /* Timing is best effort. */ }
            }
        }

        // Match Named's strict UTF-8 envelope even without a subscriber, but
        // an installed idle roster materializes neither a type string nor an SDK event.
        return payload is not null || CustomEffectTickPayload.IsValidUtf8(type)
            ? NotificationStatus.Ok
            : NotificationStatus.InvalidInput;
    }
}
