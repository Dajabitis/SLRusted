using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Hosting;

namespace SLForge.NextGen.Tests;

/// <summary>
/// Audit of host identifier reuse in the <see cref="HostCombatantIdentity"/>
/// mapping (D-021). The mapping is a stable 64-bit hash of captured durable fields
/// (player id, incarnation, network id); the ephemeral connection id is only a
/// best-effort fallback when the host captured no durable field. These tests pin
/// the guarantees the mapping can make and, just as importantly, document the
/// limits that belong to the host capture (an unchanged incarnation, or absent
/// durable fields) rather than to the hash. No identity semantics are changed by
/// this audit; the Hosting file is read-only for this task.
/// </summary>
public sealed class LifecycleIdentityReuseTests
{
    [Test("AC-POST-05 IdentityReuse_ConnectionIdIsIgnoredWhenDurableFieldsArePresent")]
    public void IdentityReuse_ConnectionIdIsIgnoredWhenDurableFieldsArePresent()
    {
        var full = HostCombatantIdentity.FromHost(5, 42, 7, 100);
        var reusedConnection = HostCombatantIdentity.FromHost(99, 42, 7, 100);
        Assert.Equal(full.Value, reusedConnection.Value,
            "reusing the local connection id cannot change a fully captured durable identity");

        var playerOnly = HostCombatantIdentity.FromHost(5, 42, 0, 0);
        var playerOnlyReusedConnection = HostCombatantIdentity.FromHost(99, 42, 0, 0);
        Assert.Equal(playerOnly.Value, playerOnlyReusedConnection.Value,
            "any single captured durable field already takes precedence over the connection id");
        Assert.NotEqual(full.Value, playerOnly.Value,
            "the durable hash mixes the fields, so missing incarnation/net id produces a different id");

        var connectionOnly = HostCombatantIdentity.FromHost(5, 0, 0, 0);
        Assert.NotEqual(full.Value, connectionOnly.Value,
            "the connection-only fallback is not the same identity as the captured durable tuple");
    }

    [Test("AC-POST-05 IdentityReuse_ReusedConnectionWithoutDurableFields_IsADocumentedCollisionLimit")]
    public void IdentityReuse_ReusedConnectionWithoutDurableFields_IsADocumentedCollisionLimit()
    {
        // The host captured no durable fields, so only the local connection id is
        // available. Two events for a player who reconnected on the same reused
        // connection id are indistinguishable: the fallback is a pure function of
        // the connection id. This is the documented best-effort limit of the
        // fallback path, not a guarantee.
        var beforeReconnect = HostCombatantIdentity.FromHost(5, 0, 0, 0);
        var afterReconnect = HostCombatantIdentity.FromHost(5, 0, 0, 0);
        Assert.Equal(beforeReconnect.Value, afterReconnect.Value,
            "the fallback is deterministic for the same connection id");
        Assert.NotEqual(EntityId.None.Value, beforeReconnect.Value,
            "a non-zero connection id maps to a non-empty entity");
        Assert.NotEqual(beforeReconnect.Value, HostCombatantIdentity.FromHost(6, 0, 0, 0).Value,
            "different connection ids map to different ids for these samples");

        // Once the host captures durable fields for the later event, the same
        // reused connection id is no longer the identity source.
        var laterWithDurable = HostCombatantIdentity.FromHost(5, 42, 7, 100);
        Assert.NotEqual(beforeReconnect.Value, laterWithDurable.Value,
            "capturing durable fields moves the event off the connection fallback");
        Assert.False(HostCombatantIdentity.HasDurableIdentity(0, 0, 0),
            "no durable field was captured for the fallback event");
        Assert.True(HostCombatantIdentity.HasDurableIdentity(42, 7, 100),
            "the later event carries a durable identity");
    }

    [Test("AC-POST-05 IdentityReuse_IncarnationSeparatesSessions_AndTheHostMustCaptureIt")]
    public void IdentityReuse_IncarnationSeparatesSessions_AndTheHostMustCaptureIt()
    {
        var firstIncarnation = HostCombatantIdentity.FromHost(5, 42, 7, 100);
        var nextIncarnation = HostCombatantIdentity.FromHost(5, 42, 7, 101);
        Assert.NotEqual(firstIncarnation.Value, nextIncarnation.Value,
            "a bumped incarnation separates two sessions even when player id, net id and connection id are reused");

        // Limit: the mapping can only separate sessions if the host actually
        // changes a durable field. With no captured incarnation the reconnect is
        // indistinguishable; with a reused connection id as the only difference it
        // still maps to the same durable identity.
        var withoutIncarnationBefore = HostCombatantIdentity.FromHost(5, 42, 7, 0);
        var withoutIncarnationAfter = HostCombatantIdentity.FromHost(9, 42, 7, 0);
        Assert.Equal(withoutIncarnationBefore.Value, withoutIncarnationAfter.Value,
            "without an incarnation the mapping cannot tell two host sessions of the same player/net id apart");
        Assert.NotEqual(withoutIncarnationBefore.Value,
            HostCombatantIdentity.FromHost(9, 42, 7, 1).Value,
            "once the host captures the new incarnation the id changes");
    }

    [Test("AC-POST-05 IdentityReuse_FallbackAndDurableDomainsAreSeparatedForSampledInputs")]
    public void IdentityReuse_FallbackAndDurableDomainsAreSeparatedForSampledInputs()
    {
        // Both paths are 64-bit FNV-1a, so collisions are theoretically possible;
        // the fallback mixes a distinct domain constant so the same numeric value
        // does not read as the same entity in the common case. This samples small
        // connection ids; it is not an exhaustive disjointness proof.
        for (var conn = 1; conn <= 32; conn++)
        {
            var fallback = HostCombatantIdentity.FromHost(conn, 0, 0, 0);
            var durable = HostCombatantIdentity.FromHost(conn, conn, 0, 0);
            Assert.NotEqual(durable.Value, fallback.Value,
                $"connection {conn}: the connection fallback must not equal the durable identity of player {conn}");
        }
    }

    [Test("AC-POST-05 IdentityReuse_AllZeroIsTheEmptyIdentity_AndSampledNonZeroTuplesAreNeverEmpty")]
    public void IdentityReuse_AllZeroIsTheEmptyIdentity_AndSampledNonZeroTuplesAreNeverEmpty()
    {
        Assert.Equal(EntityId.None.Value, HostCombatantIdentity.FromHost(0, 0, 0, 0).Value,
            "all-zero fields map to the empty identity");

        // A hash landing on zero is remapped to 1, so any non-zero input tuple
        // must yield a non-empty id. Sample the small-value grid rather than claim
        // an exhaustive proof.
        for (var conn = 0; conn <= 4; conn++)
        {
            for (var player = 0; player <= 2; player++)
            {
                for (uint net = 0; net <= 2; net++)
                {
                    for (ulong incarnation = 0; incarnation <= 1; incarnation++)
                    {
                        if (conn == 0 && player == 0 && net == 0 && incarnation == 0)
                        {
                            continue;
                        }

                        var id = HostCombatantIdentity.FromHost(conn, player, net, incarnation);
                        Assert.NotEqual(EntityId.None.Value, id.Value,
                            $"non-zero tuple ({conn},{player},{net},{incarnation}) must not map to the empty identity");
                    }
                }
            }
        }
    }

    [Test("AC-POST-05 IdentityReuse_MappingIsDeterministic_AndMixesFieldOrder")]
    public void IdentityReuse_MappingIsDeterministic_AndMixesFieldOrder()
    {
        var a = HostCombatantIdentity.FromHost(5, 42, 7, 100);
        var b = HostCombatantIdentity.FromHost(5, 42, 7, 100);
        Assert.Equal(a.Value, b.Value, "the same tuple maps to the same id on every call");

        var swapped = HostCombatantIdentity.FromHost(5, 7, 42, 100);
        Assert.NotEqual(a.Value, swapped.Value,
            "player id and net id are mixed in fixed positions, not as an unordered set");

        var differentNet = HostCombatantIdentity.FromHost(5, 42, 8, 100);
        Assert.NotEqual(a.Value, differentNet.Value, "a different network id produces a different id");

        // A negative player id is still a durable identity: it is hashed as its
        // uint bit pattern, not treated as absent (only exactly zero is absent).
        var negativePlayer = HostCombatantIdentity.FromHost(5, -1, 0, 0);
        Assert.NotEqual(EntityId.None.Value, negativePlayer.Value,
            "a negative player id is a present durable field, not the empty identity");
        Assert.NotEqual(negativePlayer.Value, HostCombatantIdentity.FromHost(5, 0, 0, 0).Value,
            "a negative player id does not fall back to the connection hash");
    }

    [Test("AC-POST-05 IdentityReuse_DescribeMatchesTheDocumentedMappingChoice")]
    public void IdentityReuse_DescribeMatchesTheDocumentedMappingChoice()
    {
        Assert.Equal("durable-identity-hash", HostCombatantIdentity.Describe(true),
            "durable mappings are labelled durable");
        Assert.Equal("connection-fallback-hash", HostCombatantIdentity.Describe(false),
            "fallback mappings are labelled as the connection fallback");

        Assert.False(HostCombatantIdentity.HasDurableIdentity(0, 0, 0), "all-zero durable fields are absent");
        Assert.True(HostCombatantIdentity.HasDurableIdentity(1, 0, 0), "a player id alone is durable");
        Assert.True(HostCombatantIdentity.HasDurableIdentity(0, 1, 0), "a net id alone is durable");
        Assert.True(HostCombatantIdentity.HasDurableIdentity(0, 0, 1), "an incarnation alone is durable");

        // The decision agrees with the mapping: an all-zero durable event maps via
        // the fallback, and adding one durable field moves it out of that path.
        var fallback = HostCombatantIdentity.FromHost(5, 0, 0, 0);
        var durable = HostCombatantIdentity.FromHost(5, 0, 1, 0);
        Assert.NotEqual(fallback.Value, durable.Value,
            "a net id alone moves the mapping from the connection fallback to the durable hash");
    }
}
