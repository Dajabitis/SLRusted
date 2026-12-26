using PlayerRoles;

namespace LabApi.Features.Extensions;

public static class RoleExtensions
{
    /// <summary>The role as such, nobody's.</summary>
    public static PlayerRoleBase GetRoleBase(this RoleTypeId roleType) => PlayerRoleBase.Of(roleType);
    public static bool IsScp(this RoleTypeId roleType) => roleType.GetTeam() == Team.SCPs;
    public static bool IsDead(this RoleTypeId roleType) => roleType.GetTeam() == Team.Dead;
    public static bool IsNtf(this RoleTypeId roleType) => roleType.GetTeam() == Team.FoundationForces;
    public static bool IsChaos(this RoleTypeId roleType) => roleType.GetTeam() == Team.ChaosInsurgency;
    public static bool IsMilitary(this RoleTypeId roleType) => roleType.IsNtf() || roleType.IsChaos();
    public static bool IsCivilian(this RoleTypeId roleType) => roleType is RoleTypeId.ClassD or RoleTypeId.Scientist;
}
