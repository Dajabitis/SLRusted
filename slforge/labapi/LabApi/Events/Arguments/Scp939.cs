using LabApi.Features.Wrappers;
using PlayerRoles.PlayableScps.Scp939;

namespace LabApi.Events.Arguments.Scp939Events
{
    using Interfaces;

    /// <summary>Once for each player that is hit.</summary>
    public class Scp939AttackingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp939AttackingEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp939AttackedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp939AttackedEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
    }

    public class Scp939CreatingAmnesticCloudEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp939CreatingAmnesticCloudEventArgs(Player player) => Player = player;
        public Player Player { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp939CreatedAmnesticCloudEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp939CreatedAmnesticCloudEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }

    /// <summary>Only when it jumps.</summary>
    public class Scp939LungingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp939LungingEventArgs(Player player, Scp939LungeState lungeState) =>
            (Player, LungeState) = (player, lungeState);
        public Player Player { get; }
        public Scp939LungeState LungeState { get; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>Only when it jumps.</summary>
    public class Scp939LungedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp939LungedEventArgs(Player player, Scp939LungeState lungeState) =>
            (Player, LungeState) = (player, lungeState);
        public Player Player { get; }
        public Scp939LungeState LungeState { get; }
    }
}
