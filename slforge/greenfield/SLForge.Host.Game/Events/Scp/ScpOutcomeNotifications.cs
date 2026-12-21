using System.Diagnostics;
using SLForge.Greenfield.Wire;
using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Native;
using SLForge.SDK.Plugin;

namespace SLForge.Host.Game;

public sealed partial class GameNotifications
{
    internal void Scp049ResurrectionCompleted(Scp049ResurrectionPostPayload value) =>
        Deliver(value, static row => row.ToEvent(),
            static plugin => plugin.EventChannels.Scp049ResurrectionCompletedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.Scp049ResurrectionCompletedChannel.Publish(payload),
            "scp049_resurrection_completed");

    // Stay on one generation-pinned roster view. The C#12 generic Deliver
    // cannot carry a ref-like borrowed span. This bounded lane must reject
    // before any subscriber or diagnostic cost, not materialize on idle.
    internal NotificationStatus Scp914ItemOutcome(Scp914ItemOutcomePayloads.Header header,
        ReadOnlySpan<Scp914ItemOutcomeRowV1> rows)
    {
        if (rows.Length != header.Count) return NotificationStatus.InvalidInput;
        const string operation = "scp914_item_outcome";
        Scp914ItemOutcomeEvent? payload = null;
        using var active = plugins.EnterCallbacks();
        for (int i = 0, count = active.Count; i < count; i++)
        {
            ActivePlugin<Plugin> item = active[i];
            if (!item.Instance.EventChannels.Scp914ItemOutcomeChannel.HasSubscribers) continue;
            if (payload is null)
            {
                // No pointers escape into the owned SDK outcome, and no
                // extra native-row array is staged. Match Named: copy once
                // into a temporary decoded array; SDK's defensive copy stays.
                var copied = new Scp914ItemOutput[rows.Length];
                for (int row = 0; row < copied.Length; row++)
                {
                    ref readonly var record = ref rows[row];
                    var raw = new Scp914ItemOutcomePayloads.RawRow(record.Kind, record.Flags,
                        record.Serial, record.ItemType, record.NetId, record.X, record.Y, record.Z,
                        record.Rounds, record.Reserved);
                    if (!Scp914ItemOutcomePayloads.TryRow(in raw, out copied[row]))
                        return NotificationStatus.InvalidInput;
                }
                payload = new Scp914ItemOutcomeEvent(header.Scene, header.Setting, header.Source, copied);
            }

            long started = Stopwatch.GetTimestamp();
            object? previous = SlForgeNative.SubscriptionTag;
            try
            {
                SlForgeNative.SubscriptionTag = item.Owner;
                item.Instance.EventChannels.Scp914ItemOutcomeChannel.Publish(payload);
            }
            catch (Exception error)
            {
                try { recordFailure(item.Owner.Id, operation, error); }
                catch (Exception) { /* Best effort; preserves neighboring generations. */ }
            }
            finally
            {
                SlForgeNative.SubscriptionTag = previous;
                try { recordCost(item.Owner.Id, operation, started); }
                catch (Exception) { /* Diagnostics do not control delivery. */ }
            }
        }
        return NotificationStatus.Ok;
    }
}
