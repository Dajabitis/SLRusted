using SLForge.NextGen.Contracts;

namespace SLForge.NextGen.Runtime.Hosting;

/// <summary>
/// Deterministic, documented mapping from Greenfield host combatant identity fields
/// to the opaque NextGen <see cref="EntityId"/> used by <see cref="ProposalOnlyBeforeDamageBridge"/>.
/// </summary>
/// <remarks>
/// <para>
/// The Greenfield BeforeDamage ingress carries two different player identifiers: a
/// local connection id (<c>Victim</c>/<c>Attacker</c>, which is ephemeral and can be
/// reused by a reconnecting player) and the captured durable identity fields
/// (<c>player_id</c>, <c>net_id</c>, <c>incarnation</c>). A connection id alone is
/// NOT safe as an entity identity across incarnations or reconnects, so this mapping
/// never uses it while any durable field is present.
/// </para>
/// <para>
/// <b>Convention.</b> When at least one of <paramref name="playerId"/>,
/// <paramref name="netId"/>, or <paramref name="incarnation"/> is non-zero, the id is
/// a 64-bit FNV-1a hash of the ordered sequence (player id, incarnation, net id).
/// Otherwise, if <paramref name="connectionId"/> is non-zero, it is a separate-domain
/// FNV-1a hash of the connection id (a best-effort local fallback for a host that did
/// not capture durable identity). All fields zero maps to <see cref="EntityId.None"/>
/// (the empty identity). A hash that lands on zero is remapped to 1 so it never reads
/// as empty.
/// </para>
/// <para>
/// The result is stable for a given tuple within and across processes, so the pre-event
/// and any future post-event can correlate the same incarnation. It is opaque: handlers
/// must treat it as a correlation handle, not as a player id, not as a persistent
/// database key, and not as an authorization token. A 64-bit hash collision is
/// theoretically possible; use <c>DamageId</c> or a future explicit identity contract
/// when exact identity is required. The mapping is session-scoped and must be
/// recomputed from host fields for each event rather than cached across rounds.
/// </para>
/// </remarks>
public static class HostCombatantIdentity
{
    private const ulong FnvOffsetBasis = 14695981039346656037UL;
    private const ulong FnvPrime = 1099511628211UL;
    private const ulong ConnectionFallbackDomain = 0x636F6E6E65637469UL;

    /// <summary>
    /// Maps the host combatant fields to an opaque <see cref="EntityId"/>. See the
    /// type remarks for the exact convention and its limits.
    /// </summary>
    /// <param name="connectionId">Local connection id (<c>BeforeDamageInput.Victim</c>/<c>Attacker</c>).</param>
    /// <param name="playerId">Captured player id; 0 when not captured.</param>
    /// <param name="netId">Captured network id; 0 when not captured.</param>
    /// <param name="incarnation">Captured player incarnation; 0 when not captured.</param>
    public static EntityId FromHost(int connectionId, int playerId, uint netId, ulong incarnation)
    {
        if (playerId == 0 && netId == 0 && incarnation == 0)
        {
            return connectionId == 0
                ? EntityId.None
                : new EntityId(unchecked((long)NonZero(HashConnection(connectionId))));
        }

        ulong hash = FnvOffsetBasis;
        Mix(ref hash, unchecked((uint)playerId));
        Mix(ref hash, incarnation);
        Mix(ref hash, netId);
        // EntityId stores the same 64 bits in a signed long; the hash domain stays ulong.
        return new EntityId(unchecked((long)NonZero(hash)));
    }

    /// <summary>
    /// True when the supplied fields describe a captured durable player identity
    /// (player id, network id, or incarnation present), as opposed to only a local
    /// connection id.
    /// </summary>
    public static bool HasDurableIdentity(int playerId, uint netId, ulong incarnation) =>
        playerId != 0 || netId != 0 || incarnation != 0;

    /// <summary>
    /// Formats the mapping decision for diagnostics/tests without exposing the opaque
    /// value as a player id.
    /// </summary>
    public static string Describe(bool durableIdentity) =>
        durableIdentity ? "durable-identity-hash" : "connection-fallback-hash";

    private static ulong HashConnection(int connectionId)
    {
        ulong hash = FnvOffsetBasis;
        Mix(ref hash, unchecked((uint)connectionId));
        Mix(ref hash, ConnectionFallbackDomain);
        return hash;
    }

    private static void Mix(ref ulong hash, ulong value)
    {
        hash ^= value;
        hash = unchecked(hash * FnvPrime);
    }

    private static ulong NonZero(ulong value) => value == 0 ? 1UL : value;
}
