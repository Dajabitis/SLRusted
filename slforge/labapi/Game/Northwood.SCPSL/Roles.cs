using UnityEngine;

namespace PlayerRoles;

public enum RoleTypeId : sbyte
{
    None = -1, Scp173, ClassD, Spectator, Scp106, NtfSpecialist, Scp049, Scientist, Scp079, ChaosConscript, Scp096,
    Scp0492, NtfSergeant, NtfCaptain, NtfPrivate, Tutorial, FacilityGuard, Scp939, CustomRole, ChaosRifleman,
    ChaosMarauder, ChaosRepressor, Overwatch, Filmmaker, Scp3114, Destroyed, Flamingo, AlphaFlamingo, ZombieFlamingo,
    NtfFlamingo, ChaosFlamingo, Scp953, DrivableChaosCar,
}

public enum Team : byte
{
    SCPs, FoundationForces, ChaosInsurgency, Scientists, ClassD, Dead, OtherAlive, Flamingos,
}

public enum RoleChangeReason : byte
{
    None, RoundStart, LateJoin, Respawn, Died, Escaped, Revived, RemoteAdmin, Destroyed, RespawnMiniwave, ItemUsage, Resurrected,
}

[Flags]
public enum RoleSpawnFlags
{
    None = 0,
    AssignInventory = 1,
    UseSpawnpoint = 2,
    ShowIntroScreen = 4,
    All = -1,
}

/// <summary>What a player plays. It names the role; of the game's modules only those with a body have one.</summary>
public class PlayerRoleBase : MonoBehaviour
{
    private protected PlayerRoleBase(RoleTypeId role) => RoleTypeId = role;

    /// <param name="hub">Whose role it is, null for the role as such.</param>
    internal static PlayerRoleBase Of(RoleTypeId role, ReferenceHub? hub = null) => role switch
    {
        RoleTypeId.Scp0492 => new PlayableScps.Scp049.Zombies.ZombieRole(role, hub),
        RoleTypeId.Flamingo or RoleTypeId.AlphaFlamingo or RoleTypeId.ZombieFlamingo => new PlayableScps.Scp1507.Scp1507Role(role, hub),
        RoleTypeId.Scp079 => new PlayableScps.Scp079.Scp079Role(),
        RoleTypeId.Scp049 => new PlayableScps.Scp049.Scp049Role(hub),
        RoleTypeId.Scp096 => new PlayableScps.Scp096.Scp096Role(hub),
        RoleTypeId.Scp106 => new PlayableScps.Scp106.Scp106Role(hub),
        RoleTypeId.Scp173 => new PlayableScps.Scp173.Scp173Role(hub),
        RoleTypeId.Scp939 => new PlayableScps.Scp939.Scp939Role(hub),
        RoleTypeId.Scp3114 => new PlayableScps.Scp3114.Scp3114Role(hub),
        _ when role.IsHuman() => new HumanRole(role, hub),
        _ when role.IsAlive() => new PlayableScps.FpcStandardScp(role, hub),
        RoleTypeId.Spectator or RoleTypeId.Overwatch => new Spectating.SpectatorRole(role, hub),
        _ => new PlayerRoleBase(role),
    };

    /// <summary>Not known here.</summary>
    public RoleChangeReason ServerSpawnReason => RoleChangeReason.None;

    public virtual RoleTypeId RoleTypeId { get; }
    public virtual Team Team => RoleTypeId.GetTeam();
}

public enum Faction : byte { SCP, FoundationStaff, FoundationEnemy, Unclassified, Flamingos }

public static class PlayerRolesUtils
{
    public static RoleTypeId GetRoleId(this ReferenceHub hub) => ReferenceHub.RoleOf(hub);
    public static Team GetTeam(this ReferenceHub hub) => hub.GetRoleId().GetTeam();
    public static Faction GetFaction(this ReferenceHub hub) => hub.GetTeam().GetFaction();
    public static bool IsAlive(this ReferenceHub hub) => hub.GetRoleId().IsAlive();
    public static Faction GetFaction(this RoleTypeId role) => role.GetTeam().GetFaction();
    public static Faction GetFaction(this Team team) => team switch
    {
        Team.SCPs => Faction.SCP,
        Team.Flamingos => Faction.Flamingos,
        Team.FoundationForces or Team.Scientists => Faction.FoundationStaff,
        Team.ChaosInsurgency or Team.ClassD => Faction.FoundationEnemy,
        _ => Faction.Unclassified,
    };

    /// <summary>As <c>sl_game::roles::team_of</c>.</summary>
    public static Team GetTeam(this RoleTypeId role) => role switch
    {
        RoleTypeId.ClassD => Team.ClassD,
        RoleTypeId.Scientist => Team.Scientists,
        RoleTypeId.FacilityGuard or RoleTypeId.NtfSpecialist or RoleTypeId.NtfSergeant or RoleTypeId.NtfCaptain
            or RoleTypeId.NtfPrivate or RoleTypeId.NtfFlamingo => Team.FoundationForces,
        RoleTypeId.ChaosConscript or RoleTypeId.ChaosRifleman or RoleTypeId.ChaosMarauder
            or RoleTypeId.ChaosRepressor or RoleTypeId.ChaosFlamingo => Team.ChaosInsurgency,
        RoleTypeId.Scp173 or RoleTypeId.Scp106 or RoleTypeId.Scp049 or RoleTypeId.Scp0492 or RoleTypeId.Scp096
            or RoleTypeId.Scp079 or RoleTypeId.Scp939 or RoleTypeId.Scp3114 or RoleTypeId.Scp953
            or RoleTypeId.ZombieFlamingo => Team.SCPs,
        RoleTypeId.Flamingo or RoleTypeId.AlphaFlamingo => Team.Flamingos,
        RoleTypeId.Tutorial or RoleTypeId.CustomRole => Team.OtherAlive,
        _ => Team.Dead,
    };

    public static bool IsAlive(this RoleTypeId role) => role.GetTeam() != Team.Dead;
    public static bool IsHuman(this RoleTypeId role) => role.GetTeam() is not (Team.Dead or Team.SCPs or Team.Flamingos);
}
