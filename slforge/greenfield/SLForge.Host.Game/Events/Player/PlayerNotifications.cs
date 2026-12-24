using System.Diagnostics;
using SLForge.Host.Loader;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Hosting;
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
    internal void PlayerHealed(int connectionId, uint netId, int playerId, ulong incarnation, float amount, float healthAfter)
    {
        Deliver((connectionId, netId, playerId, incarnation, amount, healthAfter),
            static s => new PlayerHealedEvent(s.connectionId, s.netId, s.playerId, s.incarnation, s.amount, s.healthAfter),
            static plugin => plugin.EventChannels.PlayerHealedChannel.HasSubscribers,
            static (plugin, value) => plugin.EventChannels.PlayerHealedChannel.Publish(value),
            "player_healed", eager: true);
    }

    // BeforeDamage is a synchronous decision, not a notification. Each interested
    // generation gets a fresh event staged from the previous accepted proposal.
    //
    // When the opt-in NextGen bridge is active, ONE managed pre-damage path owns the
    // event: NextGen handlers run first, then this method runs the authentic legacy
    // SDK damage loop (the production "legacy-compat" row) exactly once with the
    // resulting amount and sticky cancellation. ON therefore never silently drops a
    // legacy subscriber, and ON with zero NextGen handlers still reaches legacy.
    // The bridge is proposal-only (no commit, no AfterDamage); native applies once.
    // The separate post-commit AfterDamage path is additive and reaches NextGen only
    // through the native after callback when both NextGen and the private route are on.
    internal (double Damage, bool Cancelled) BeforeDamage(
        in BeforeDamageInput input,
        double damage,
        bool cancelled,
        string? nativeDamageId = null)
    {
        if (nextGenBeforeDamage is not null)
        {
            BeforeDamageProposalResult? proposal = null;
            try
            {
                // Identity mapping: durable identity fields first, connection id only as
                // the documented fallback (see HostCombatantIdentity). The connection id
                // alone is not safe across reconnects/incarnations.
                EntityId victim = HostCombatantIdentity.FromHost(
                    input.Victim, input.VictimPlayerId, input.VictimNetId, input.VictimIncarnation);
                EntityId attacker = input.HasAttacker != 0
                    ? HostCombatantIdentity.FromHost(
                        input.Attacker, input.AttackerPlayerId, input.AttackerNetId, input.AttackerIncarnation)
                    : EntityId.None;
                proposal = nextGenBeforeDamage.Propose(
                    victim,
                    attacker,
                    damage,
                    cancelled,
                    ((DamageKind)input.KindTag).ToString(),
                    nativeDamageId);
            }
            catch (Exception error)
            {
                // A bridge fault must not drop legacy subscribers. Discard the NextGen
                // result, keep the original seed values, and run the authentic legacy
                // loop below so the event still has exactly one managed decision path.
                try { recordFailure("nextgen-before-damage", "before_damage", error); }
                catch (Exception) { /* Diagnostics cannot change the decision. */ }
            }

            if (proposal is { Succeeded: true })
            {
                // The legacy-compat row always runs, even when NextGen cancelled: a veto is
                // sticky, and legacy subscribers still observe the event with cancelled=true.
                damage = proposal.Damage;
                cancelled = proposal.Cancelled;
            }
            else if (proposal is not null)
            {
                // A failed bridge is not a NextGen proposal: keep the original seed and
                // still invoke the legacy loop below (no skipped subscribers).
                var failure = new InvalidOperationException(
                    $"NextGen BeforeDamage proposal failed ({proposal.Status}): {proposal.Error?.Message ?? "no detail"}");
                try { recordFailure("nextgen-before-damage", "before_damage", failure); }
                catch (Exception) { /* Diagnostics cannot change the decision. */ }
            }
        }

        const string operation = "before_damage";
        using var active = plugins.EnterCallbacks();
        for (int i = 0, count = active.Count; i < count; i++)
        {
            ActivePlugin<Plugin> item = active[i];
            var plugin = item.Instance;
            if (!plugin.EventChannels.HasDamageSubscribers) continue;

            var args = BeforeDamageEvent.FromHost(input.Victim, input.VictimNetId, input.VictimPlayerId, input.VictimIncarnation,
                input.HasAttacker != 0 ? input.Attacker : null, input.AttackerNetId, input.AttackerPlayerId, input.AttackerIncarnation,
                damage, cancelled, (DamageKind)input.KindTag, (DamageTranslation)input.Translation,
                input.VictimRole, input.VictimIsScp != 0, input.VictimGodMode != 0);
            long started = Stopwatch.GetTimestamp();
            object? previous = SlForgeNative.SubscriptionTag;
            try
            {
                SlForgeNative.SubscriptionTag = item.Owner;
                plugin.DispatchDamageTyped(args); // The SDK restores each failed typed handler's own changes.

                // Preserve an untouched native value (including the -1 sentinel).
                // A committed veto remains sticky even if an amount is rejected.
                cancelled |= args.IsCancelled;
                if (!args.Damage.Equals(damage) &&
                    (!double.IsFinite(args.Damage) || args.Damage is < 0 or > BeforeDamageEvent.MaxDamage))
                    throw new ArgumentOutOfRangeException(nameof(args.Damage), "Invalid damage value.");
                damage = args.Damage;
            }
            catch (Exception error)
            {
                try { recordFailure(item.Owner.Id, operation, error); }
                catch (Exception) { /* Diagnostics cannot stop evaluation. */ }
            }
            finally
            {
                SlForgeNative.SubscriptionTag = previous;
                try { recordCost(item.Owner.Id, operation, started); }
                catch (Exception) { /* Timing is best effort. */ }
            }
        }
        return (damage, cancelled);
    }

    internal void PlayerHandcuffed(HandcuffedPostV1 value) =>
        Deliver(value, static v => new PlayerHandcuffedEvent(v.Victim.ConnectionId, v.Victim.NetId,
                v.Victim.PlayerId, v.Victim.Incarnation, v.Attacker.ConnectionId != -1 ? v.Attacker.ConnectionId : null, v.Attacker.NetId, v.Attacker.PlayerId, v.Attacker.Incarnation),
            static plugin => plugin.EventChannels.PlayerHandcuffedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.PlayerHandcuffedChannel.Publish(payload), "player_handcuffed");

    internal void PlayerHandcuffsRemoved(HandcuffsRemovedPostV1 value) =>
        Deliver(value, static v => new PlayerHandcuffsRemovedEvent(v.Victim.ConnectionId, v.Victim.NetId,
                v.Victim.PlayerId, v.Victim.Incarnation, (HandcuffsRemovedCause)v.Cause),
            static plugin => plugin.EventChannels.PlayerHandcuffsRemovedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.PlayerHandcuffsRemovedChannel.Publish(payload), "player_handcuffs_removed");

    internal void PlayerAdded(PlayerEvent value) =>
        Deliver(value, static v => v,
            static plugin => plugin.HasPlayerSubscribers(1),
            static (plugin, player) => plugin.DispatchPlayerTyped(1, player),
            "player_added");

    internal void PlayerJoined(PlayerEvent value) =>
        Deliver(value, static v => v,
            static plugin => plugin.HasPlayerSubscribers(2),
            static (plugin, player) => plugin.DispatchPlayerTyped(2, player),
            "player_joined");

    internal void PlayerEscaped(PlayerEscapedPostV1 value) =>
        Deliver(value, static v => new PlayerEscapedEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId,
                v.Actor.Incarnation, (EscapeScenario)v.Scenario, (RoleTypeId)v.NewRole),
            static plugin => plugin.EventChannels.PlayerEscapedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.PlayerEscapedChannel.Publish(payload),
            "player_escaped");

    internal void PlayerTeleported(PlayerTeleportedPostV1 value) =>
        Deliver(value, static v => new PlayerTeleportedEvent(v.Actor.ConnectionId, v.Actor.NetId, v.Actor.PlayerId,
                v.Actor.Incarnation, new System.Numerics.Vector3(v.FromX, v.FromY, v.FromZ),
                new System.Numerics.Vector3(v.ToX, v.ToY, v.ToZ)),
            static plugin => plugin.EventChannels.PlayerTeleportedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.PlayerTeleportedChannel.Publish(payload),
            "player_teleported");

    internal void PlayerLeaving(PlayerIdentityV1 value) =>
        Deliver(value, static v => new PlayerEvent(v.ConnectionId, v.NetId, v.PlayerId, v.Incarnation),
            static plugin => plugin.HasPlayerSubscribers(3),
            static (plugin, player) => plugin.DispatchPlayerTyped(3, player),
            "player_leaving");

    internal void SpectatingTargetChanged(LocalObservationPayloads.Spectating value) =>
        Deliver(value, static v => v.ToEvent(),
            static plugin => plugin.EventChannels.SpectatingTargetChangedChannel.HasSubscribers,
            static (plugin, payload) => plugin.EventChannels.SpectatingTargetChangedChannel.Publish(payload),
            "spectating_target_changed");

    internal void RoleChanged(RoleChangedEvent value) =>
        Deliver(value, static v => v, static p => p.EventChannels.RoleChangedChannel.HasSubscribers,
            static (p, v) => p.EventChannels.RoleChangedChannel.Publish(v),
            "role_changed");

    internal void PlayerDied(PlayerDiedEvent value) =>
        Deliver(value, static v => v, static p => p.EventChannels.PlayerDiedChannel.HasSubscribers,
            static (p, v) => p.EventChannels.PlayerDiedChannel.Publish(v),
            "player_died");
}
