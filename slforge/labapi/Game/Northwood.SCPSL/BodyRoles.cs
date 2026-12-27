extern alias sdk;
using Mirror;
using PlayerRoles.FirstPersonControl;
using UnityEngine;

namespace PlayerRoles
{
    public class HumanRole : FpcStandardRoleBase
    {
        internal HumanRole(RoleTypeId role, ReferenceHub? hub) : base(role, hub) { }

        /// <summary>Whether the role belongs to a named unit.</summary>
        public bool UsesUnitNames => Respawning.NamingRules.NamingRulesManager.TryGetNamingRule(Team, out _);
    }
}

namespace PlayerRoles.PlayableScps
{
    public class FpcStandardScp : FpcStandardRoleBase { internal FpcStandardScp(RoleTypeId role, ReferenceHub? hub) : base(role, hub) { } }
}

namespace PlayerRoles.PlayableScps.Scp049.Zombies
{
    public class ZombieRole : FpcStandardScp { internal ZombieRole(RoleTypeId role, ReferenceHub? hub) : base(role, hub) { } }
}

namespace PlayerRoles.PlayableScps.Scp1507
{
    public class Scp1507Role : FpcStandardScp { internal Scp1507Role(RoleTypeId role, ReferenceHub? hub) : base(role, hub) { } }
}

namespace PlayerRoles.FirstPersonControl
{
    public interface IFpcRole
    {
        FirstPersonMovementModule FpcModule { get; }
    }

    /// <summary>A role with a body.</summary>
    public class FpcStandardRoleBase : PlayerRoleBase, IFpcRole
    {
        private protected FpcStandardRoleBase(RoleTypeId role, ReferenceHub? hub) : base(role) => FpcModule = new FirstPersonMovementModule(hub);
        public FirstPersonMovementModule FpcModule { get; }
    }

    public class FirstPersonMovementModule : MonoBehaviour
    {
        private readonly ReferenceHub? _hub;

        internal FirstPersonMovementModule(ReferenceHub? hub)
        {
            _hub = hub;
            CharController = new CharacterController(hub is not null && ServerTurn.IsOpen && hub.Player.TryGetFacts(out var facts) ? facts.BodyHeight : 0);
        }

        public CharacterController CharController { get; }
        public FpcMouseLook MouseLook { get; } = new();
        public Vector3 Position => _hub is null ? Vector3.zero : _hub.transform.position;
    }

    public class FpcMouseLook
    {
        internal FpcMouseLook() { }

        /// <summary>Zeros: these are for messages, which the server writes itself.</summary>
        public void GetSyncValues(byte waypointId, out ushort syncH, out ushort syncV) => (syncH, syncV) = (0, 0);
    }
}

namespace PlayerRoles.Spectating
{
    /// <summary>It only remembers who should be hidden. A player that a plugin makes invisible looks like a
    /// spectator to the others and so leaves their list.</summary>
    public static class SpectatableVisibilityManager
    {
        private static readonly HashSet<ReferenceHub> Hidden = [];

        public static void SetHidden(ReferenceHub hub, bool hidden) => _ = hidden ? Hidden.Add(hub) : Hidden.Remove(hub);
        public static bool IsHidden(ReferenceHub hub) => Hidden.Contains(hub);
        internal static void Forget(ReferenceHub hub) => Hidden.Remove(hub);
        internal static void ForgetAll() => Hidden.Clear();
    }
}

namespace RelativePositioning
{
    /// <summary>It only becomes relative when it is written.</summary>
    public readonly struct RelativePosition(Vector3 targetPos) : NetworkMessage
    {
        public RelativePosition(ReferenceHub hub) : this(hub.transform.position) { }
        public Vector3 Position { get; } = targetPos;
    }

    public static class RelativePositionSerialization
    {
        /// <summary>While the server cannot be asked it is nowhere, which is a zero.</summary>
        public static void WriteRelativePosition(this NetworkWriter writer, RelativePosition msg)
        {
            byte[] written = ServerTurn.IsOpen
                ? sdk::SLForge.SDK.World.GameVisuals.WriteRelativePosition(new(msg.Position.x, msg.Position.y, msg.Position.z))
                : [0];
            foreach (byte part in written)
                writer.WriteByte(part);
        }
    }
}

namespace PlayerStatsSystem
{
    public abstract class StatBase
    {
        private protected StatBase(ReferenceHub hub) => Hub = hub;
        public ReferenceHub Hub { get; }
        public abstract float CurValue { get; set; }
        public abstract float MinValue { get; }
        public abstract float MaxValue { get; set; }
    }

    public class HealthStat : StatBase
    {
        internal HealthStat(ReferenceHub hub) : base(hub) { }

        public override float CurValue
        {
            get => ServerTurn.IsOpen && Hub.Player.Stats.TryGetHealth(out float health) ? health : 0;
            set => ServerTurn.Do(() => Hub.Player.Stats.TrySetHealth(value));
        }

        public override float MinValue => 0;

        public override float MaxValue
        {
            get => ServerTurn.IsOpen && Hub.Player.Stats.TryGetMaxHealth(out float health) ? health : 0;
            set => ServerTurn.Do(() => Hub.Player.Stats.TrySetMaxHealth(value));
        }

        public bool FullyHealed => CurValue >= MaxValue;
        public void ServerHeal(float healAmount) => ServerTurn.Do(() => Hub.Player.TryHeal(healAmount));
    }
}
