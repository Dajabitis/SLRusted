using System;
using SLForge.NextGen.Contracts;

namespace SLForge.Testing;

/// <summary>
/// Fixed, synthetic damage fixtures for tests that must not read production captures
/// or the shared language-neutral fixture set. The values are invented; they encode
/// no game rule, mitigation policy or other runtime behaviour. The <c>BeforeDamage</c>
/// factory returns a fresh mutable working copy on every call, while
/// <c>AfterDamage</c> returns the immutable committed payload.
/// </summary>
public static class IndependentDamageFixtures
{
    /// <summary>Synthetic stable damage id used when a caller does not supply one.</summary>
    public const string DefaultDamageId = "fixture-damage-0001";

    /// <summary>Synthetic damage type label used when a caller does not supply one.</summary>
    public const string DefaultDamageType = "fixture-bullet";

    /// <summary>Proposed damage amount before handlers run.</summary>
    public const double DefaultOriginalAmount = 40d;

    /// <summary>
    /// Committed amount for the synthetic post-event. It is deliberately lower than
    /// <see cref="DefaultOriginalAmount"/>; the difference is fixture data only.
    /// </summary>
    public const double DefaultAppliedAmount = 30d;

    /// <summary>Synthetic victim revision attached to the committed payload.</summary>
    public const long DefaultVictimRevision = 7;

    /// <summary>Synthetic victim identity; it is not a real room/entity identifier.</summary>
    public static readonly EntityId DefaultVictim = new(9001);

    /// <summary>Synthetic attacker identity; it is not a real room/entity identifier.</summary>
    public static readonly EntityId DefaultAttacker = new(9002);

    /// <summary>Creates a fresh pre-event working copy with the fixture defaults.</summary>
    public static BeforeDamageArgs BeforeDamage(
        string? damageId = null,
        EntityId? victim = null,
        EntityId? attacker = null,
        double originalAmount = DefaultOriginalAmount,
        string? damageType = null) =>
        new(
            damageId ?? DefaultDamageId,
            victim ?? DefaultVictim,
            attacker ?? DefaultAttacker,
            originalAmount,
            damageType ?? DefaultDamageType);

    /// <summary>Creates an immutable post-event payload with the fixture defaults.</summary>
    public static AfterDamageArgs AfterDamage(
        string? damageId = null,
        EntityId? victim = null,
        EntityId? attacker = null,
        double originalAmount = DefaultOriginalAmount,
        double appliedAmount = DefaultAppliedAmount,
        string? damageType = null,
        long victimRevision = DefaultVictimRevision,
        bool killed = false) =>
        new(
            damageId ?? DefaultDamageId,
            victim ?? DefaultVictim,
            attacker ?? DefaultAttacker,
            originalAmount,
            appliedAmount,
            damageType ?? DefaultDamageType,
            victimRevision,
            killed);
}
