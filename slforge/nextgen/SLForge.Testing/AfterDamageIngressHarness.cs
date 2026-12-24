using System;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Hosting;

namespace SLForge.Testing;

/// <summary>
/// Test seam for the native post-commit ingress. Situations build it over a fresh
/// <see cref="EventBus"/>, subscribe post handlers, and call
/// <see cref="DispatchCommitted"/> once per simulated native committed action.
/// The harness never runs game logic, never reads health, and never creates a post
/// event on its own: it only constructs the <see cref="AfterDamageArgs"/> that the
/// native post callback would carry and delegates to the production
/// <see cref="NextGenAfterDamageDispatcher"/>, which owns duplicate suppression,
/// dispatch and fault isolation. No post event is synthesized by the before-damage
/// bridge or by this helper.
/// </summary>
public sealed class AfterDamageIngressHarness
{
    /// <summary>Creates the harness with either a shared or a fresh bus.</summary>
    public AfterDamageIngressHarness(EventBus? bus = null)
    {
        Bus = bus ?? new EventBus();
        Dispatcher = new NextGenAfterDamageDispatcher(Bus);
    }

    /// <summary>The NextGen bus the dispatcher posts to.</summary>
    public EventBus Bus { get; }

    /// <summary>The production duplicate-guarded dispatcher under test.</summary>
    public NextGenAfterDamageDispatcher Dispatcher { get; }

    /// <summary>Subscribes a post handler through the ordinary production registration surface.</summary>
    public EventSubscription Subscribe(
        IEventOwner owner,
        SLForge.NextGen.Runtime.Events.EventHandler<AfterDamageArgs> handler,
        int priority = 0,
        string? handlerName = null) =>
        Bus.SubscribeAfterDamage(owner, handler, priority, handlerName);

    /// <summary>
    /// Builds the arguments a native post callback carries after a real commit:
    /// the already-applied amount and post-commit revision are inputs, never derived
    /// here. The caller is responsible for passing values from the committed action.
    /// </summary>
    public static AfterDamageArgs CommittedArgs(
        string damageId,
        EntityId victim,
        EntityId attacker,
        double originalAmount,
        double appliedAmount,
        string damageType,
        long victimRevision,
        bool killed) =>
        new(damageId, victim, attacker, originalAmount, appliedAmount, damageType, victimRevision, killed);

    /// <summary>
    /// Dispatches one native post callback through the production dispatcher. Call
    /// this exactly once per committed action; a repeated call for the same damage id
    /// exercises the duplicate guard.
    /// </summary>
    public AfterDamageDispatchResult DispatchCommitted(AfterDamageArgs args) => Dispatcher.Dispatch(args);
}
