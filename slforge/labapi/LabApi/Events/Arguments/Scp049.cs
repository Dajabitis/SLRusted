using LabApi.Features.Wrappers;

namespace LabApi.Events.Arguments.Scp049Events
{
    using Interfaces;

    public class Scp049ResurrectedBodyEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp049ResurrectedBodyEventArgs(Player target, Player player) =>
            (Target, Player) = (target, player);
        public Player Target { get; }
        public Player Player { get; }
    }

    public class Scp049AttackingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp049AttackingEventArgs(Player player, Player target, bool instantKill) =>
            (Player, Target, InstantKill) = (player, target, instantKill);
        public Player Player { get; }
        public Player Target { get; }
        public bool InstantKill { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp049AttackedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp049AttackedEventArgs(Player player, Player target, bool instantKill) =>
            (Player, Target, InstantKill) = (player, target, instantKill);
        public Player Player { get; }
        public Player Target { get; }
        public bool InstantKill { get; }
    }

    public class Scp049UsingSenseEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp049UsingSenseEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp049UsedSenseEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp049UsedSenseEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
    }

    public class Scp049UsingDoctorsCallEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp049UsingDoctorsCallEventArgs(Player player) => Player = player;
        public Player Player { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp049UsedDoctorsCallEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp049UsedDoctorsCallEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }
}
