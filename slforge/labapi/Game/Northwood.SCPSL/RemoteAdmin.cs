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
    // Has no RoleSyncEvent: every player sees the same role of someone.
    public static class FpcServerPositionDistributor { }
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
