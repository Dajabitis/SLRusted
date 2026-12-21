using System.Diagnostics;
using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Plugin;
using SLForge.SDK.Native;
using SLForge.Greenfield.Wire;

namespace SLForge.Host.Game;

public sealed partial class GameNotifications
{
    internal void EffectStateChanged(StockEffectStateV1 value, string name) =>
        Deliver((value, name), static row =>
        {
            var v = row.value;
            return new EffectStateChangedEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId, v.Actor.Incarnation,
                row.name, (byte)v.Intensity, v.Enabled != 0);
        }, static plugin => plugin.EventChannels.EffectStateChangedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.EffectStateChangedChannel.Publish(payload), "effect_changed");

    internal void CustomEffectApplied(CustomEffectPostV1 value, string type) =>
        Deliver((value, type), static row =>
        {
            var v = row.value;
            return new CustomEffectAppliedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation,
                row.type, v.InstanceGeneration, v.Intensity, v.Remaining);
        }, static plugin => plugin.EventChannels.CustomEffectAppliedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.CustomEffectAppliedChannel.Publish(payload), "custom_effect_applied");

    internal void CustomEffectRemoved(CustomEffectPostV1 value, string type) =>
        Deliver((value, type), static row =>
        {
            var v = row.value;
            return new CustomEffectRemovedEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation,
                row.type, v.InstanceGeneration, (CustomEffectRemovedCause)v.Cause);
        }, static plugin => plugin.EventChannels.CustomEffectRemovedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.CustomEffectRemovedChannel.Publish(payload), "custom_effect_removed");

    internal CustomEffectProposal BeforeCustomEffectApplied(PlayerIdentityV1 owner, string typeId, CustomEffectProposal staged)
    {
        const string operation = "before_custom_effect_applied";
        using var active = plugins.EnterCallbacks();
        for (int i = 0, count = active.Count; i < count; i++)
        {
            ActivePlugin<Plugin> item = active[i];
            var plugin = item.Instance;
            if (!plugin.EventChannels.HasBeforeCustomEffectAppliedSubscribers) continue;
            var args = new BeforeCustomEffectAppliedEvent(owner.ConnectionId, owner.NetId, owner.PlayerId,
                owner.Incarnation, typeId, staged.Intensity, staged.Duration, staged.HealPerSec, staged.Cancelled != 0);
            long started = Stopwatch.GetTimestamp();
            object? previous = SlForgeNative.SubscriptionTag;
            try
            {
                SlForgeNative.SubscriptionTag = item.Owner;
                plugin.DispatchBeforeCustomEffectAppliedTyped(args);
                if (args.IsCancelled) staged.Cancelled = 1;
                bool unchanged = args.Intensity.Equals(staged.Intensity)
                    && args.DurationSeconds.Equals(staged.Duration) && args.HealPerSecond.Equals(staged.HealPerSec);
                if (!unchanged && (!float.IsFinite(args.Intensity) || args.Intensity is < 0 or > BeforeCustomEffectAppliedEvent.MaxIntensity
                    || !float.IsFinite(args.DurationSeconds) || args.DurationSeconds is <= 0 or > BeforeCustomEffectAppliedEvent.MaxDurationSeconds
                    || !float.IsFinite(args.HealPerSecond) || args.HealPerSecond is < 0 or > BeforeCustomEffectAppliedEvent.MaxHealPerSecond))
                    throw new ArgumentOutOfRangeException(nameof(args), "Invalid custom effect parameters");
                staged.Intensity = args.Intensity;
                staged.Duration = args.DurationSeconds;
                staged.HealPerSec = args.HealPerSecond;
            }
            catch (Exception error)
            {
                try { recordFailure(item.Owner.Id, operation, error); }
                catch (Exception) { }
            }
            finally
            {
                SlForgeNative.SubscriptionTag = previous;
                try { recordCost(item.Owner.Id, operation, started); }
                catch (Exception) { }
            }
        }
        return staged;
    }
}
