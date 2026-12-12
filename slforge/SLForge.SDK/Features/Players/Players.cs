namespace SLForge.SDK;

/// <summary>
/// Player queries over the authoritative ABI. The integer overload is a connection ID,
/// not a Remote Admin player ID. Only handles identify a particular incarnation.
/// </summary>
public static class Players
{
    /// <summary>Snapshot of existing non-negative connections (host included, dummies excluded).
    /// Does not imply authentication or readiness. Explicitly filter for your use case.</summary>
    public static IReadOnlyList<Player> List
    {
        get
        {
            var handles = SlForgeGame.ReadPlayerHandles();
            var players = new Player[handles.Length];
            for (int i = 0; i < handles.Length; i++) players[i] = Get(handles[i]);
            return Array.AsReadOnly(players);
        }
    }

    /// <summary>Number of players in <see cref="List"/> at call time.</summary>
    public static int Count => List.Count;

    /// <summary>All listed players whose current role type matches. Each match is a separate host read.</summary>
    public static IReadOnlyList<Player> Get(RoleTypeId role)
    {
        var matches = new List<Player>();
        foreach (var candidate in List)
            if (candidate.Role.Type == role) matches.Add(candidate);
        return matches.AsReadOnly();
    }

    /// <summary>All listed players whose current team matches. Each match is a separate host read.</summary>
    public static IReadOnlyList<Player> Get(TeamId team)
    {
        var matches = new List<Player>();
        foreach (var candidate in List)
            if (candidate.Role.Team == team) matches.Add(candidate);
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

    public static bool TryGetByPlayerId(int playerId, out Player player)
    {
        foreach (var candidate in List)
            if (candidate.PlayerId == playerId) { player = candidate; return true; }
        player = default;
        return false;
    }

    public static bool TryGetByNetId(uint netId, out Player player)
    {
        foreach (var candidate in List)
            if (candidate.NetId == netId) { player = candidate; return true; }
        player = default;
        return false;
    }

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

    public static bool TryGet(int connectionId, out Player player) =>
        SlForgeGame.TryGetPlayer(connectionId, out player);

    public static Player Get(EntityHandle handle) => TryGet(handle, out var player)
        ? player : throw new GameEntityUnavailableException($"Player handle {handle} is unavailable");

    public static Player Get(int connectionId) => TryGet(connectionId, out var player)
        ? player : throw new GameEntityUnavailableException($"No player for connection {connectionId}");
}
