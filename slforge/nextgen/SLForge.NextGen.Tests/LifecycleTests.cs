using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Lifecycle;
using SLForge.NextGen.Runtime.Scheduling;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Generation-unload and round-epoch tests. A generation owns its subscriptions and
/// deferred work; ending the generation (unload) or the round must make that work
/// disappear or be refused. Scheduler-specific deferred-work tests live in
/// DeferredSchedulerTests; these tests cover the shared owner tokens and the lease ledger.
/// </summary>
public sealed class LifecycleTests
{
    [Test("AC-PRE-06 Unload_LeaseRegistry_RevokesSubscriptionsAndTimers_NoHandlerOrTimerRuns")]
    public void Unload_LeaseRegistry_RevokesSubscriptionsAndTimers_NoHandlerOrTimerRuns()
    {
        var bus = new EventBus();
        var owner = new EventOwner("alpha", 1);
        var registry = new GenerationLeaseRegistry(GenerationId.FromValue("alpha", 1));
        var revoked = new List<string>();
        var handlerCalls = 0;
        var timerCalls = 0;

        var subscription = bus.SubscribeBeforeDamage(owner, _ => handlerCalls++, 0, "alpha");
        registry.Register("subscription", () =>
        {
            revoked.Add("subscription");
            subscription.Dispose();
        });
        registry.Register("timer", () =>
        {
            revoked.Add("timer");
            timerCalls++;
        });

        Assert.Equal(2, registry.Count, "both resources are tracked by the generation ledger");
        registry.RevokeAll();

        Assert.True(registry.IsRevoked, "the generation ledger is revoked");
        Assert.Equal(0, registry.Count, "no leases remain tracked after unload");
        Assert.SequenceEqual(new[] { "timer", "subscription" }, revoked,
            "the ledger revokes in reverse registration order");
        Assert.Equal(1, timerCalls, "the timer's revoke action runs exactly once");
        Assert.Equal(0, handlerCalls, "the handler is unregistered, not merely skipped");
        Assert.Equal(0, bus.SubscriptionCount, "the bus no longer holds the subscription");

        bus.BeforeDamage.Dispatch(new BeforeDamageArgs("dmg-unload-1", new EntityId(10), EntityId.None, 5d, "bullet"));
        Assert.Equal(0, handlerCalls, "a later dispatch cannot reach the unloaded generation's handler");
        Assert.Equal(1, timerCalls, "a later turn cannot run the unloaded timer's action again");

        registry.RevokeAll();
        Assert.Equal(1, timerCalls, "unload is idempotent; revoke actions keep running exactly once");
    }

    [Test("Unload_DisposedLease_RevokesOnce_AndLeavesRegistryConsistent")]
    public void Unload_DisposedLease_RevokesOnce_AndLeavesRegistryConsistent()
    {
        var registry = new GenerationLeaseRegistry(GenerationId.FromValue("alpha", 1));
        var calls = 0;
        var lease = registry.Register("timer", () => calls++);
        Assert.Equal(1, registry.Count, "lease is tracked after registration");

        lease.Dispose();
        lease.Dispose();

        Assert.Equal(1, calls, "explicit dispose runs the revoke action exactly once");
        Assert.True(lease.IsRevoked, "lease reports revoked");
        Assert.Equal(GenerationLeaseRevokeReason.DisposedByOwner, lease.RevokeReason, "reason is the owner's dispose");
        Assert.Equal(0, registry.Count, "revoked lease is no longer tracked");
    }

    [Test("Unload_DisposedMiddleLease_IsNotRetainedForRevokePass")]
    public void Unload_DisposedMiddleLease_IsNotRetainedForRevokePass()
    {
        var registry = new GenerationLeaseRegistry(GenerationId.FromValue("alpha", 1));
        var revoked = new List<string>();
        var first = registry.Register("first", () => revoked.Add("first"));
        var middle = registry.Register("middle", () => revoked.Add("middle"));
        var last = registry.Register("last", () => revoked.Add("last"));

        middle.Dispose();
        Assert.Equal(2, registry.Count, "only the live leases remain registered");
        registry.RevokeAll();

        Assert.SequenceEqual(new[] { "middle", "last", "first" }, revoked,
            "explicit disposal runs once and remaining leases revoke in reverse registration order");
        Assert.Equal(2L, registry.RevocationCount, "the unload pass attempts only the two remaining live leases");
        Assert.Equal(GenerationLeaseRevokeReason.DisposedByOwner, middle.RevokeReason, "dispose reason is preserved");
        Assert.Equal(GenerationLeaseRevokeReason.GenerationUnloaded, first.RevokeReason, "first remaining lease is unloaded");
        Assert.Equal(GenerationLeaseRevokeReason.GenerationUnloaded, last.RevokeReason, "last remaining lease is unloaded");
        Assert.Equal(0, registry.Count, "all leases have left the ledger");

        registry.RevokeAll();
        Assert.Equal(2L, registry.RevocationCount, "the unload pass remains idempotent");
        Assert.Equal(3, revoked.Count, "no revoke action runs twice");
    }

    [Test("Unload_LeaseRegisteredAfterRevoke_IsRevokedImmediately")]
    public void Unload_LeaseRegisteredAfterRevoke_IsRevokedImmediately()
    {
        var registry = new GenerationLeaseRegistry(GenerationId.FromValue("alpha", 1));
        registry.RevokeAll();

        var calls = 0;
        var lateLease = registry.Register("timer", () => calls++);

        Assert.Equal(1, calls, "a registration racing with unload is revoked immediately");
        Assert.True(lateLease.IsRevoked, "the late lease is already revoked");
        Assert.Equal(GenerationLeaseRevokeReason.GenerationUnloaded, lateLease.RevokeReason,
            "reason is generation unload, not an owner dispose");
        Assert.Equal(0, registry.Count, "the late lease is not left tracked");
    }

    [Test("Unload_RevokeActionException_IsRecordedAndRemainingLeasesStillRevoked")]
    public void Unload_RevokeActionException_IsRecordedAndRemainingLeasesStillRevoked()
    {
        var registry = new GenerationLeaseRegistry(GenerationId.FromValue("alpha", 1));
        var surviving = false;
        registry.Register("timer-ok", () => surviving = true);
        registry.Register("timer-throws", () => throw new InvalidOperationException("revoke action failed"));

        registry.RevokeAll(); // must not throw

        Assert.True(surviving, "the remaining revoke action still ran after the first one threw");
        Assert.NotNull(registry.LastRevokeError, "the first revoke exception is recorded");
        Assert.True(registry.LastRevokeError is InvalidOperationException, "the recorded error is the original exception");
        Assert.True(registry.IsRevoked, "the registry still reaches the revoked state");
        Assert.Equal(0, registry.Count, "no leases remain after the exception");
    }

    [Test("AC-POST-05 RoundEpoch_EndRound_InvalidatesPreviouslyCapturedEpoch")]
    public void RoundEpoch_EndRound_InvalidatesPreviouslyCapturedEpoch()
    {
        var source = new RoundEpochSource(initialSession: 7, initialRound: 0);
        var captured = source.Current;

        var next = source.EndRound();

        Assert.Equal(new RoundEpoch(1, 7), next, "EndRound advances the round and keeps the session");
        Assert.False(source.IsCurrent(captured), "deferred work captured before EndRound is stale");
        Assert.True(source.IsCurrent(next), "work captured for the new round is current");
        Assert.NotEqual(captured, source.Current, "the epoch identity changed");
    }

    [Test("AC-POST-05 RoundEpoch_BeginSession_InvalidatesOldSessionEvenAtSameRoundNumber")]
    public void RoundEpoch_BeginSession_InvalidatesOldSessionEvenAtSameRoundNumber()
    {
        var source = new RoundEpochSource(initialSession: 7, initialRound: 0);
        var oldRound0 = source.Current;
        source.EndRound(); // round 1, session 7
        var nextSession = source.BeginSession(8);

        Assert.Equal(new RoundEpoch(0, 8), nextSession, "a new session resets the round and changes the session id");
        Assert.False(source.IsCurrent(oldRound0), "work from the previous session is stale");
        Assert.False(source.IsCurrent(new RoundEpoch(1, 7)), "work from the previous session's later round is stale");
        Assert.True(source.IsCurrent(nextSession), "only the new session's epoch is current");
    }

    [Test("AC-POST-05 RoundEpoch_BeginSession_RejectsOlderAndEqualSessionWithoutChangingCurrent")]
    public void RoundEpoch_BeginSession_RejectsOlderAndEqualSessionWithoutChangingCurrent()
    {
        var source = new RoundEpochSource(initialSession: 7, initialRound: 2);
        source.EndRound();
        var current = source.Current;

        Assert.Throws<InvalidOperationException>(() => source.BeginSession(6),
            "a numerically older session cannot be installed");
        Assert.Equal(current, source.Current, "the rejected older session leaves the current epoch unchanged");

        var equal = Assert.Throws<InvalidOperationException>(() => source.BeginSession(7),
            "an equal session cannot be installed");
        Assert.Contains("already the current server session", equal.Message,
            "an equal session keeps the existing rejection message");
        Assert.Equal(current, source.Current, "the rejected equal session leaves the current epoch unchanged");
    }

    [Test("AC-POST-05 RoundEpoch_StaleEpochCanNeverBecomeCurrentAgain")]
    public void RoundEpoch_StaleEpochCanNeverBecomeCurrentAgain()
    {
        var source = new RoundEpochSource(initialSession: 3, initialRound: 2);
        source.EndRound();
        source.EndRound();

        Assert.Throws<InvalidOperationException>(() => source.Set(new RoundEpoch(1, 3)),
            "an earlier round in the same session cannot be installed again");
        Assert.True(source.IsCurrent(new RoundEpoch(4, 3)), "the current epoch is unchanged");

        var oldSessionEpoch = new RoundEpoch(0, 2);
        Assert.Throws<InvalidOperationException>(() => source.Set(oldSessionEpoch),
            "a prior session cannot be installed again");
    }

    [Test("GameClock_AdvanceIsDeterministic_MonotonicAndRejectsNegativeSteps")]
    public void GameClock_AdvanceIsDeterministic_MonotonicAndRejectsNegativeSteps()
    {
        var clock = new GameClock(initialTick: 10);

        Assert.Equal(10L, clock.Tick, "clock starts at the supplied deterministic tick");
        Assert.Equal(15L, clock.Advance(5), "advance returns the new tick");
        Assert.Equal(15L, clock.Tick, "tick reflects the advance");
        Assert.Throws<ArgumentOutOfRangeException>(() => clock.Advance(-1), "the clock is monotonic");
        Assert.Throws<InvalidOperationException>(() => clock.Set(14), "moving backwards is rejected");
        Assert.Equal(15L, clock.Tick, "rejected changes leave the tick untouched");
    }

    [Test("AC-PRE-06 Unload_Generation_AutoRevokesBusSubscription_NoHandlerAfterUnload")]
    public void Unload_Generation_AutoRevokesBusSubscription_NoHandlerAfterUnload()
    {
        var bus = new EventBus();
        var generation = new PluginGeneration(GenerationId.FromValue("alpha", 3));
        Assert.True(generation.Enable(), "the generation is enabled and active");
        var handlerCalls = 0;
        bus.SubscribeBeforeDamage(generation, _ => handlerCalls++, 0, "auto-revoked");

        bus.BeforeDamage.Dispatch(new BeforeDamageArgs("dmg-auto-1", new EntityId(10), EntityId.None, 5d, "bullet"));
        Assert.Equal(1, handlerCalls, "the handler runs while its owning generation is enabled");

        generation.Unload();
        Assert.Equal(0, bus.SubscriptionCount, "unloading the generation auto-revoked its bus subscription");
        bus.BeforeDamage.Dispatch(new BeforeDamageArgs("dmg-auto-2", new EntityId(10), EntityId.None, 5d, "bullet"));
        Assert.Equal(1, handlerCalls, "no handler invocation after the owning generation unloaded");
    }
}
