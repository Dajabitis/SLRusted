using Mirror;
using PlayerRoles;

namespace RemoteAdmin.Communication
{
    // The dummy menu of Remote Admin is the server's own. Plugins that add to it load, but their
    // entries do not show.
    public abstract class RaClientDataRequest
    {
        public abstract int DataId { get; }
        public virtual void ReceiveData(CommandSender sender, string data) { }
        protected abstract void GatherData();
    }

    public class RaDummyActions : RaClientDataRequest
    {
        internal RaDummyActions() { }
        public override int DataId => 9;
        public override void ReceiveData(CommandSender sender, string data) => base.ReceiveData(sender, data);
        protected override void GatherData() { }
    }
}

namespace NetworkManagerUtils.Dummies
{
    public readonly struct DummyAction(string name, Action action)
    {
        public readonly string Name = name;
        public readonly Action Action = action;
    }
}

namespace PlayerRoles.FirstPersonControl
{
    public class FpcStateProcessor
    {
        internal FpcStateProcessor() { }
        /// <summary>Everything: the server's raycasts only meet what also stops players.</summary>
        public static UnityEngine.LayerMask Mask => -1;
    }
}

namespace PlayerRoles.FirstPersonControl.NetworkMessages
{
    public static class FpcServerPositionDistributor
    {
        // Plugins reach for this field by its name.
        private static Func<ReferenceHub, ReferenceHub, RoleTypeId, NetworkWriter, RoleTypeId>? _roleSyncEvent;

        /// <summary>The role that the second player is told the first one has.</summary>
        public static event Func<ReferenceHub, ReferenceHub, RoleTypeId, NetworkWriter, RoleTypeId> RoleSyncEvent
        {
            add => _roleSyncEvent += value;
            remove => _roleSyncEvent -= value;
        }

        internal static bool IsRoleSyncUsed => _roleSyncEvent is not null;
        internal static void Forget() => _roleSyncEvent = null;

        /// <param name="unit">
        /// What the plugin wrote first. The game puts that before the role's own data, which begins with the
        /// unit for Foundation forces; the server writes the rest itself.
        /// </param>
        internal static RoleTypeId RoleFor(ReferenceHub target, ReferenceHub viewer, RoleTypeId role, out byte? unit)
        {
            NetworkWriter writer = new();
            RoleTypeId seen = _roleSyncEvent?.Invoke(target, viewer, role, writer) ?? role;
            unit = writer.Written.Count > 0 && seen.GetTeam() == Team.FoundationForces ? writer.Written[0] : null;
            return seen;
        }
    }
}

namespace Respawning.NamingRules
{
    public abstract class UnitNamingRule { internal UnitNamingRule() { } }

    internal sealed class NineTailedFoxNamingRule : UnitNamingRule { }

    public static class NamingRulesManager
    {
        private static readonly UnitNamingRule Rule = new NineTailedFoxNamingRule();

        /// <summary>Stays empty; the server keeps the names of its units.</summary>
        public static Dictionary<Team, List<string>> GeneratedNames = [];

        public static bool TryGetNamingRule(Team team, out UnitNamingRule? rule) =>
            (rule = team == Team.FoundationForces ? Rule : null) is not null;
    }
}
