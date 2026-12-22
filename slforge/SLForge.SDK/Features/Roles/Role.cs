using System.Numerics;

namespace SLForge.SDK.Features.Roles;

/// <summary>Role identifiers from the 15.0 server. Unknown future IDs remain representable.</summary>
public enum RoleTypeId
{
    None = -1, Scp173 = 0, ClassD = 1, Spectator = 2, Scp106 = 3,
    NtfSpecialist = 4, Scp049 = 5, Scientist = 6, Scp079 = 7, ChaosConscript = 8,
    Scp096 = 9, Scp0492 = 10, NtfSergeant = 11, NtfCaptain = 12, NtfPrivate = 13,
    Tutorial = 14, FacilityGuard = 15, Scp939 = 16, CustomRole = 17,
    ChaosRifleman = 18, ChaosMarauder = 19, ChaosRepressor = 20, Overwatch = 21,
    Filmmaker = 22, Scp3114 = 23, Destroyed = 24, Flamingo = 25, AlphaFlamingo = 26,
    ZombieFlamingo = 27, NtfFlamingo = 28, ChaosFlamingo = 29, Scp953 = 30, DrivableChaosCar = 31,
}

public enum TeamId
{
    Scps = 0, FoundationForces = 1, ChaosInsurgency = 2, Scientists = 3,
    ClassD = 4, Dead = 5, OtherAlive = 6, Flamingos = 7,
}

/// <summary>
/// Spawn behaviour flags for a role assignment, mirroring the game's
/// <c>PlayerRoles.RoleSpawnFlags</c> values. This is an <see cref="int"/> flags enum:
/// <see cref="All"/> is -1 exactly as in the game. On the wire to the owning client the
/// game sends one byte, i.e. unchecked <c>(byte)flags</c>, so <see cref="All"/> becomes
/// 0xFF. The SDK performs that conversion; plugin code never casts flags to a byte itself.
/// Unknown bits inside 0..255 are preserved; other negative values and values above 255
/// are rejected by <see cref="Role.TrySet"/>.
/// </summary>
[Flags]
public enum RoleSpawnFlags
{
    None = 0,
    AssignInventory = 1,
    UseSpawnpoint = 2,
    ShowIntroScreen = 4,
    All = -1,
}

internal static class RoleSpawnFlagsWire
{
    /// <summary>Public flags to the single byte sent to the client.</summary>
    internal static byte ToWireByte(RoleSpawnFlags flags)
    {
        int value = (int)flags;
        if (value == -1) return byte.MaxValue;
        if (value is < 0 or > byte.MaxValue)
            throw new ArgumentOutOfRangeException(nameof(flags), flags, "RoleSpawnFlags must be All (-1) or a byte value");
        return (byte)value;
    }

    /// <summary>Wire byte received from the host back to the public enum. 0xFF is All.</summary>
    internal static RoleSpawnFlags FromWireByte(byte value) =>
        value == byte.MaxValue ? RoleSpawnFlags.All : (RoleSpawnFlags)value;
}

/// <summary>Copied authoritative role fields, not a Unity role instance.</summary>
public readonly record struct RoleSnapshot(RoleTypeId Type, TeamId Team, bool IsAlive,
    Vector3 StoredPosition, float StoredYaw)
{
    public bool IsScp => Team == TeamId.Scps;
    public bool IsDead => !IsAlive;
    public bool IsSpectator => Type == RoleTypeId.Spectator;
}

/// <summary>
/// Handle-backed view of one player's current role. Prefer <see cref="Read"/> when several
/// fields are needed; each convenience property is a separate host read.
/// </summary>
public readonly struct Role : IEquatable<Role>
{
    public EntityHandle Handle { get; }
    internal Role(EntityHandle handle) => Handle = handle;

    /// <summary>Captures role type, team, alive state and stored pose in one host read.</summary>
    public RoleSnapshot Read() => PlayerStateSnapshot.RoleOf(SlForgeGame.ReadPlayerState(Handle));

    /// <summary>Like <see cref="Read"/> but false when this player generation is gone.</summary>
    public bool TryRead(out RoleSnapshot snapshot)
    {
        bool ok = SlForgeGame.TryReadPlayerState(Handle, out var state);
        snapshot = ok ? PlayerStateSnapshot.RoleOf(state) : default;
        return ok;
    }
    public RoleTypeId Type => Read().Type;
    public TeamId Team => Read().Team;
    public bool IsAlive => Read().IsAlive;
    public bool IsDead => !IsAlive;
    public bool IsScp => Team == TeamId.Scps;
    public bool IsSpectator => Type == RoleTypeId.Spectator;

    /// <summary>Assigns through the native role lifecycle; rejects unsupported or unavailable roles.</summary>
    public bool TrySet(RoleTypeId role, RoleSpawnFlags flags = RoleSpawnFlags.All) =>
        SlForgeGame.SetRole(Handle, role, flags);

    /// <summary>Assigns a role; throws when the host rejects the assignment.</summary>
    public void Set(RoleTypeId role, RoleSpawnFlags flags = RoleSpawnFlags.All)
    {
        if (!TrySet(role, flags))
            throw new GameEntityUnavailableException($"Role {(int)role} cannot be assigned to this player");
    }

    /// <summary>Live comparison against a role type; each comparison is a host read.</summary>
    public static bool operator ==(Role left, RoleTypeId right) => left.Type == right;
    public static bool operator !=(Role left, RoleTypeId right) => left.Type != right;
    public static bool operator ==(RoleTypeId left, Role right) => right.Type == left;
    public static bool operator !=(RoleTypeId left, Role right) => right.Type != left;

    /// <summary>Identity equality by player handle (no host read).</summary>
    public bool Equals(Role other) => Handle == other.Handle;
    public override bool Equals(object? obj) => obj is Role other && Equals(other);
    public override int GetHashCode() => Handle.GetHashCode();
    public static bool operator ==(Role left, Role right) => left.Handle == right.Handle;
    public static bool operator !=(Role left, Role right) => left.Handle != right.Handle;
}
