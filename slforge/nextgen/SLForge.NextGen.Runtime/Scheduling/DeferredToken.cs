using System;

namespace SLForge.NextGen.Runtime.Scheduling;

/// <summary>
/// Opaque ownership token carried by deferred work and validated again when the
/// work becomes due. It can name a player, an entity, an arbitrary key, or any
/// combination of them, so a single scheduled callback can belong to both a
/// player and an entity. Tokens are value types; combining two tokens produces a
/// new token and never mutates either input.
/// </summary>
public readonly record struct DeferredToken(long? PlayerId = null, long? EntityId = null, string? Key = null)
{
    /// <summary>The empty token (no parts). Its work is validated by generation and epoch only.</summary>
    public static DeferredToken None => default;

    /// <summary>True when no token part is set.</summary>
    public bool IsEmpty => PlayerId is null && EntityId is null && Key is null;

    /// <summary>Token naming only a player.</summary>
    public static DeferredToken ForPlayer(long playerId)
    {
        if (playerId <= 0)
        {
            throw new ArgumentOutOfRangeException(nameof(playerId), playerId, "A player id must be positive.");
        }

        return new DeferredToken(playerId, null, null);
    }

    /// <summary>Token naming only an entity.</summary>
    public static DeferredToken ForEntity(long entityId)
    {
        if (entityId <= 0)
        {
            throw new ArgumentOutOfRangeException(nameof(entityId), entityId, "An entity id must be positive.");
        }

        return new DeferredToken(null, entityId, null);
    }

    /// <summary>Token naming only an arbitrary plugin-defined key.</summary>
    public static DeferredToken ForKey(string key)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(key);
        return new DeferredToken(null, null, key);
    }

    /// <summary>Returns a copy of this token with the player part set.</summary>
    public DeferredToken WithPlayer(long playerId)
    {
        if (playerId <= 0)
        {
            throw new ArgumentOutOfRangeException(nameof(playerId), playerId, "A player id must be positive.");
        }

        return this with { PlayerId = playerId };
    }

    /// <summary>Returns a copy of this token with the entity part set.</summary>
    public DeferredToken WithEntity(long entityId)
    {
        if (entityId <= 0)
        {
            throw new ArgumentOutOfRangeException(nameof(entityId), entityId, "An entity id must be positive.");
        }

        return this with { EntityId = entityId };
    }

    /// <summary>Returns a copy of this token with the key part set.</summary>
    public DeferredToken WithKey(string key)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(key);
        return this with { Key = key };
    }

    /// <summary>
    /// Combines two tokens. Parts set on only one side are copied; parts set on
    /// both sides must agree, otherwise an <see cref="ArgumentException"/> is
    /// thrown rather than silently picking a winner.
    /// </summary>
    public static DeferredToken Combine(DeferredToken left, DeferredToken right)
    {
        return new DeferredToken(
            CombinePart(left.PlayerId, right.PlayerId, nameof(PlayerId)),
            CombinePart(left.EntityId, right.EntityId, nameof(EntityId)),
            CombinePart(left.Key, right.Key, nameof(Key)));
    }

    /// <summary>
    /// True when this token carries every part set on <paramref name="filter"/>
    /// (a subset match). An empty filter matches nothing. Used by
    /// <see cref="DeferredScheduler.CancelByToken"/> to cancel all work belonging
    /// to a player, an entity, or a combined owner.
    /// </summary>
    public bool Matches(DeferredToken filter)
    {
        if (filter.IsEmpty)
        {
            return false;
        }

        if (filter.PlayerId is not null && PlayerId != filter.PlayerId)
        {
            return false;
        }

        if (filter.EntityId is not null && EntityId != filter.EntityId)
        {
            return false;
        }

        if (filter.Key is not null && !string.Equals(Key, filter.Key, StringComparison.Ordinal))
        {
            return false;
        }

        return true;
    }

    private static long? CombinePart(long? left, long? right, string name)
    {
        if (left is not null && right is not null && left != right)
        {
            throw new ArgumentException($"The two tokens disagree on {name} ({left} vs {right}).", name);
        }

        return left ?? right;
    }

    private static string? CombinePart(string? left, string? right, string name)
    {
        if (left is not null && right is not null && !string.Equals(left, right, StringComparison.Ordinal))
        {
            throw new ArgumentException($"The two tokens disagree on {name}.", name);
        }

        return left ?? right;
    }

    public override string ToString() =>
        IsEmpty
            ? "token:none"
            : $"token(player={PlayerId?.ToString() ?? "-"}, entity={EntityId?.ToString() ?? "-"}, key={Key ?? "-"})";
}
