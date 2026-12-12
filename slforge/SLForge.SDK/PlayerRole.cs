using System.Numerics;

namespace SLForge.SDK;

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

[Flags]
public enum RoleSpawnFlags : byte
{
    None = 0, AssignInventory = 1, UseSpawnpoint = 2, ShowIntroScreen = 4, All = 255
}

/// <summary>Copied authoritative role fields, not a Unity role instance.</summary>
public readonly record struct PlayerRoleSnapshot(RoleTypeId Type, TeamId Team, bool IsAlive,
    Vector3 StoredPosition, float StoredYaw);

public readonly struct PlayerRole
{
    public EntityHandle Handle { get; }
    internal PlayerRole(EntityHandle handle) => Handle = handle;
    /// <summary>Assigns through the native role lifecycle; rejects unsupported or unavailable roles.</summary>
    public bool TrySet(RoleTypeId role, RoleSpawnFlags flags = RoleSpawnFlags.All) => SlForgeGame.SetRole(Handle, role, flags);
    public PlayerRoleSnapshot Read() => PlayerStateSnapshot.RoleOf(SlForgeGame.ReadPlayerState(Handle));
    public RoleTypeId Type => Read().Type;
    public TeamId Team => Read().Team;
    public bool IsAlive => Read().IsAlive;
}
