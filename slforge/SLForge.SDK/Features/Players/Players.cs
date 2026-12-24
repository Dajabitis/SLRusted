namespace SLForge.SDK.Features.Players;

/// <summary>
/// Player queries over the authoritative ABI. ID spaces are never interchangeable:
/// a connection ID (transport slot, reused), a Remote Admin player ID, and a network
/// ID are different numbers — every lookup names its space. Only handles identify a
/// particular incarnation.
/// </summary>
public static class Players
{
    /// <summary>Snapshot of existing non-negative connections (host included, dummies excluded).
    /// Does not imply authentication or readiness. Explicitly filter for your use case.</summary>
    public static IReadOnlyList<Player> List => Read(SlForgeGame.ReadPlayerHandles());

    /// <summary>Snapshot of the dummies, which <see cref="List"/> leaves out. Their connection IDs are below -1.</summary>
    public static IReadOnlyList<Player> Dummies => Read(SlForgeGame.ReadDummies());

    private static IReadOnlyList<Player> Read(EntityHandle[] handles)
    {
        var players = new List<Player>(handles.Length);
        foreach (var handle in handles)
        {
            // A player can disconnect between the list read and the lookup;
            // skipped, not fatal (context/thread errors still throw).
            if (TryGet(handle, out var player)) players.Add(player);
        }
        return players.AsReadOnly();
    }

    /// <summary>Number of listed players, via a count-only host probe (no list materialization).</summary>
    public static int Count => SlForgeGame.ReadPlayerHandleCount();

    /// <summary>All listed players whose current role type matches. Each match is a separate host read.</summary>
    public static IReadOnlyList<Player> Get(RoleTypeId role)
    {
        return WhereRole(role, static (snapshot, requested) => snapshot.Type == requested);
    }

    /// <summary>All listed players whose current team matches. Each match is a separate host read.</summary>
    public static IReadOnlyList<Player> Get(TeamId team)
    {
        return WhereRole(team, static (snapshot, requested) => snapshot.Team == requested);
    }

    /// <summary>Reads each role once and skips players who left after capturing the roster.</summary>
    public static IReadOnlyList<Player> WhereRole(Func<RoleSnapshot, bool> predicate)
    {
        ArgumentNullException.ThrowIfNull(predicate);
        return WhereRole(predicate, static (snapshot, test) => test(snapshot));
    }

    private static IReadOnlyList<Player> WhereRole<T>(T value, Func<RoleSnapshot, T, bool> predicate)
    {
        var matches = new List<Player>();
        foreach (var candidate in List)
            if (candidate.Role.TryRead(out var role) && predicate(role, value)) matches.Add(candidate);
        return matches.AsReadOnly();
    }

    /// <summary>All listed players matching the predicate, evaluated in list order.</summary>
    public static IReadOnlyList<Player> Get(Func<Player, bool> predicate)
    {
        ArgumentNullException.ThrowIfNull(predicate);
        var matches = new List<Player>();
        foreach (var candidate in List)
            if (predicate(candidate)) matches.Add(candidate);
        return matches.AsReadOnly();
    }

    /// <summary>
    /// Command-style target lookup: Remote Admin player ID, then exact nickname
    /// (case-insensitive), then a unique case-insensitive nickname prefix.
    /// Ambiguous or unknown queries return false.
    /// </summary>
    public static bool TryFind(string query, out Player player)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(query);
        var text = query.Trim();
        var candidates = List;
        if (int.TryParse(text, out var playerId))
        {
            foreach (var candidate in candidates)
                if (candidate.PlayerId == playerId) { player = candidate; return true; }
        }

        // Do not return an ambiguous prefix before seeing a possible later exact match.
        // Conversely, never allow the first of two identical names to win by iteration order.
        var matches = new NameMatches();
        foreach (var candidate in candidates)
            if (candidate.TryGetNickname(out var nickname) && nickname is not null)
                matches.Add(candidate, nickname, text);
        return matches.TryGet(out player);
    }

    internal struct NameMatches
    {
        Player best;
        bool hasMatch, exact, ambiguous;

        internal void Add(Player candidate, string nickname, string text)
        {
            if (!nickname.StartsWith(text, StringComparison.OrdinalIgnoreCase)) return;
            bool isExact = nickname.Length == text.Length;
            if (hasMatch && isExact == exact) { ambiguous = true; return; }
            if (exact) return;
            best = candidate;
            exact = isExact;
            hasMatch = true;
            ambiguous = false;
        }

        internal readonly bool TryGet(out Player player)
        {
            player = hasMatch && !ambiguous ? best : default;
            return hasMatch && !ambiguous;
        }
    }

    public static bool TryGetByPlayerId(int playerId, out Player player)
    {
        foreach (var candidate in List)
            if (candidate.PlayerId == playerId) { player = candidate; return true; }
        player = default;
        return false;
    }

    public static Player GetByPlayerId(int playerId) => TryGetByPlayerId(playerId, out var player)
        ? player : throw new GameEntityUnavailableException($"No player with Remote Admin ID {playerId}");

    public static bool TryGetByNetId(uint netId, out Player player)
    {
        foreach (var candidate in List)
            if (candidate.NetId == netId) { player = candidate; return true; }
        player = default;
        return false;
    }

    public static Player GetByNetId(uint netId) => TryGetByNetId(netId, out var player)
        ? player : throw new GameEntityUnavailableException($"No player with network ID {netId}");

    /// <summary>All exact nickname matches; names need not be unique.</summary>
    public static IReadOnlyList<Player> FindByNickname(string nickname)
    {
        ArgumentNullException.ThrowIfNull(nickname);
        var matches = new List<Player>();
        foreach (var candidate in List)
            if (candidate.TryGetNickname(out var name) && string.Equals(name, nickname, StringComparison.Ordinal))
                matches.Add(candidate);
        return matches.AsReadOnly();
    }

    public static bool TryGet(EntityHandle handle, out Player player) =>
        SlForgeGame.TryGetPlayer(handle, out player);

    /// <summary>By transport connection ID. Reused after disconnect — prefer handles for anything deferred.</summary>
    public static bool TryGetByConnectionId(int connectionId, out Player player) =>
        SlForgeGame.TryGetPlayer(connectionId, out player);

    public static Player Get(EntityHandle handle) => TryGet(handle, out var player)
        ? player : throw new GameEntityUnavailableException($"Player handle {handle} is unavailable");

    /// <summary>By transport connection ID. Reused after disconnect — prefer handles for anything deferred.</summary>
    public static Player GetByConnectionId(int connectionId) => TryGetByConnectionId(connectionId, out var player)
        ? player : throw new GameEntityUnavailableException($"No player for connection {connectionId}");
}
