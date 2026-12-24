using System.Reflection;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Events;
using SLForge.NextGen.Runtime.Revisions;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Compile-time and runtime immutability checks for the AfterDamage payload.
/// <see cref="AfterDamageArgs"/> is generated with get-only properties, so a handler
/// cannot legally write back into the event. These tests prove the surface has no
/// writable member, that a reflective write attempt fails, and that the committed
/// outcome and world state are unchanged by such an attempt.
/// </summary>
public sealed class DamageImmutabilityTests
{
    private static readonly EntityId VictimId = new(42);
    private static readonly EntityId AttackerId = new(7);

    [Test("AC-POST-02 AC-POST-03 AfterDamageImmutable_HasNoWritableMember_AndReflectiveWriteAttemptCannotChangeTheSnapshot")]
    public void AfterDamageImmutable_HasNoWritableMember_AndReflectiveWriteAttemptCannotChangeTheSnapshot()
    {
        const BindingFlags publicInstance = BindingFlags.Public | BindingFlags.Instance;

        var properties = typeof(AfterDamageArgs).GetProperties(publicInstance);
        Assert.NotEmpty(properties, "the post payload exposes readable committed values");
        foreach (var property in properties)
        {
            Assert.False(property.CanWrite, $"{property.Name} must be get-only on AfterDamageArgs");
            Assert.Null(property.GetSetMethod(nonPublic: false), $"{property.Name} must not have a public setter");
            Assert.Null(property.GetSetMethod(nonPublic: true), $"{property.Name} must not have any setter");
        }

        Assert.Empty(typeof(AfterDamageArgs).GetFields(publicInstance), "AfterDamageArgs must not expose writable public fields");

        var declaredMethods = typeof(AfterDamageArgs)
            .GetMethods(publicInstance | BindingFlags.DeclaredOnly)
            .Select(m => m.Name)
            .ToArray();
        var mutators = declaredMethods
            .Where(n => n.StartsWith("Set", StringComparison.Ordinal) ||
                        n.StartsWith("Cancel", StringComparison.Ordinal) ||
                        n.StartsWith("Copy", StringComparison.Ordinal) ||
                        n.StartsWith("Add", StringComparison.Ordinal) ||
                        n.StartsWith("Remove", StringComparison.Ordinal) ||
                        n.StartsWith("Clear", StringComparison.Ordinal))
            .ToArray();
        Assert.Empty(mutators, "AfterDamageArgs must expose no public mutator methods");

        // Now exercise the real post dispatch: a handler attempts a reflective write.
        var world = new FakeDamageWorld().Seed(VictimId, health: 100d, generation: 1, revision: 0);
        var bus = new EventBus();
        var pipeline = new DamagePipeline(bus, world);
        var owner = new EventOwner("alpha", 1);
        AfterDamageArgs? captured = null;
        var writeAttempts = 0;
        var writeRejected = false;

        bus.SubscribeAfterDamage(owner, args =>
        {
            captured = args;
            foreach (var property in typeof(AfterDamageArgs).GetProperties(BindingFlags.Public | BindingFlags.Instance))
            {
                writeAttempts++;
                try
                {
                    var replacement = property.PropertyType.IsValueType
                        ? Activator.CreateInstance(property.PropertyType)
                        : string.Empty;
                    property.SetValue(args, replacement);
                }
                catch (Exception)
                {
                    writeRejected = true; // expected: get-only payload refuses the write
                }
            }
        }, 0, "write-attempt");

        var outcome = pipeline.ApplyDamage(new DamageRequest
        {
            DamageId = "dmg-immutable",
            Attacker = AttackerId,
            Victim = VictimId,
            VictimGeneration = 1,
            Amount = 25d,
            DamageType = "bullet",
        });

        Assert.True(outcome.IsSuccess, "the commit succeeds; the post-handler write attempt is not fatal");
        Assert.NotNull(captured, "the handler received the post payload");
        Assert.True(writeAttempts > 0, "the test exercised the write path");
        Assert.True(writeRejected, "every reflective write attempt was refused by the get-only surface");
        Assert.Equal(25d, captured!.AppliedAmount, "the committed snapshot value is intact");
        Assert.Equal(25d, captured.OriginalAmount, "the original amount is intact");
        Assert.Equal(1L, captured.VictimRevision, "the committed revision is intact");
        Assert.Equal("dmg-immutable", captured.DamageId, "the damage id is intact");
        Assert.Equal("bullet", captured.DamageType, "the damage type is intact");
        Assert.False(captured.Killed, "the killed flag is intact");
        Assert.True(outcome.Value!.Committed, "the world commit still stands");
        Assert.Equal(25d, outcome.Value.AppliedAmount, "the outcome payload is unchanged");
        Assert.Equal(new Revision(1), world.RevisionOf(VictimId), "the world revision is unchanged after the attempted write");
        Assert.Equal(75d, world.HealthOf(VictimId), "the committed world state is unchanged after the attempted write");
        Assert.Equal(1, world.MutationCount, "the post write attempt caused no additional mutation");
    }

    [Test("AC-POST-03 AfterDamageImmutable_OutcomeCollectionsCannotBeMutatedByCallers")]
    public void AfterDamageImmutable_OutcomeCollectionsCannotBeMutatedByCallers()
    {
        var world = new FakeDamageWorld().Seed(VictimId, health: 100d, generation: 1, revision: 0);
        var bus = new EventBus();
        var pipeline = new DamagePipeline(bus, world);
        var owner = new EventOwner("alpha", 1);
        bus.SubscribeBeforeDamage(owner, _ => { }, 0, "pre");
        bus.SubscribeAfterDamage(owner, _ => { }, 0, "post");

        var outcome = pipeline.ApplyDamage(new DamageRequest
        {
            DamageId = "dmg-readonly",
            Attacker = AttackerId,
            Victim = VictimId,
            VictimGeneration = 1,
            Amount = 10d,
            DamageType = "bullet",
        });

        Assert.True(outcome.IsSuccess, "the action commits");
        var before = outcome.Value!.BeforeHandlers;
        var after = outcome.Value.AfterHandlers;
        Assert.Null(before as List<HandlerInvocation>, "BeforeHandlers is not a mutable List");
        Assert.Null(after as List<HandlerInvocation>, "AfterHandlers is not a mutable List");
        Assert.Throws<NotSupportedException>(() => ((IList<HandlerInvocation>)before).Add(null!),
            "callers cannot append to the pre-handler trace");
        Assert.Throws<NotSupportedException>(() => ((IList<HandlerInvocation>)after).Add(null!),
            "callers cannot append to the post-handler trace");
        Assert.Equal(1, before.Count, "the trace is unchanged");
        Assert.Equal(1, after.Count, "the trace is unchanged");
    }
}
