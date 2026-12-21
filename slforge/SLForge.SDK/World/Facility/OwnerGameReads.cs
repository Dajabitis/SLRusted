namespace SLForge.SDK.World;

/// <summary>A player identity reported by the current world, without a live player reference.</summary>
public readonly record struct PlayerRosterEntry(EntityHandle Handle, uint NetId, int PlayerId);

/// <summary>Optional read capabilities bound to a single plugin generation.</summary>
public readonly struct OwnerGameReads
{
    private readonly Func<IReadOnlyList<PlayerRosterEntry>>? roster;
    private readonly Func<MapSnapshot>? map;
    internal readonly Func<int, ulong, SLForge.SDK.Features.Players.PlayerIdentity?>? CommandSender;

    internal OwnerGameReads(Func<IReadOnlyList<PlayerRosterEntry>>? roster, Func<MapSnapshot>? map,
        Func<int, ulong, SLForge.SDK.Features.Players.PlayerIdentity?>? commandSender = null)
    {
        this.roster = roster;
        this.map = map;
        CommandSender = commandSender;
    }

    /// <summary>Whether this host offers the optional roster read.</summary>
    public bool HasPlayerRoster => roster is not null;

    /// <summary>Whether this host offers all three reads required for map capture.</summary>
    public bool HasMap => map is not null;

    /// <summary>Copies the actual roster under the current owner-command read scope.</summary>
    /// <exception cref="NotSupportedException">This generation was offered no roster capability.</exception>
    public IReadOnlyList<PlayerRosterEntry> ReadPlayerRoster() => roster is { } read ? read()
        : throw new NotSupportedException("The owning host did not offer player roster reads.");

    /// <summary>Captures the three facility lists consecutively under the same owner-command scope.</summary>
    /// <exception cref="NotSupportedException">This generation was offered no complete map capability.</exception>
    public MapSnapshot CaptureMap() => map is { } read ? read()
        : throw new NotSupportedException("The owning host did not offer complete map reads.");
}
