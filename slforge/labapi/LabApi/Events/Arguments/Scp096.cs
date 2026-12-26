using LabApi.Features.Wrappers;

namespace LabApi.Events.Arguments.Scp096Events
{
    using Interfaces;

    public class Scp096AddingTargetEventArgs : EventArgs, Interfaces.IPlayerEvent, Interfaces.ICancellableEvent
    {
        internal Scp096AddingTargetEventArgs(Player player, Player target, bool wasLooking) => (Player, Target, WasLooking) = (player, target, wasLooking);
        public Player Player { get; }
        public Player Target { get; }
        /// <summary>Rather than for hurting SCP-096.</summary>
        public bool WasLooking { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp096AddedTargetEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp096AddedTargetEventArgs(Player player, Player target, bool wasLooking) =>
            (Player, Target, WasLooking) = (player, target, wasLooking);
        public Player Player { get; }
        public Player Target { get; }
        public bool WasLooking { get; }
    }

    public class Scp096ChargingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp096ChargingEventArgs(Player player) => Player = player;
        public Player Player { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp096ChargedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp096ChargedEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }

    public class Scp096PryingGateEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp096PryingGateEventArgs(Player player, Gate gate) =>
            (Player, Gate) = (player, gate);
        public Player Player { get; }
        public Gate Gate { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp096PriedGateEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp096PriedGateEventArgs(Player player, Gate gate) =>
            (Player, Gate) = (player, gate);
        public Player Player { get; }
        public Gate Gate { get; }
    }

    public class Scp096TryingNotToCryEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp096TryingNotToCryEventArgs(Player player) => Player = player;
        public Player Player { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp096TriedNotToCryEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp096TriedNotToCryEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }
}
