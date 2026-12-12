namespace SLForge.SDK;

/// <summary>Convenience queries over the authoritative team and role API. Not an ability controller.</summary>
public static class Scps
{
    public static IReadOnlyList<Player> List => Array.AsReadOnly(Players.List.Where(p => p.Role.Team == TeamId.Scps).ToArray());
}
