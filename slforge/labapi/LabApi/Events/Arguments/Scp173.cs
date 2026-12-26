using LabApi.Features.Wrappers;
using UnityEngine;

namespace LabApi.Events.Arguments.Scp173Events
{
    using Interfaces;

    public class Scp173BreakneckSpeedChangingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp173BreakneckSpeedChangingEventArgs(Player player, bool active) =>
            (Player, Active) = (player, active);
        public Player Player { get; }
        public bool Active { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp173BreakneckSpeedChangedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp173BreakneckSpeedChangedEventArgs(Player player, bool active) =>
            (Player, Active) = (player, active);
        public Player Player { get; }
        public bool Active { get; }
    }

    public class Scp173CreatingTantrumEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp173CreatingTantrumEventArgs(Player player) => Player = player;
        public Player Player { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp173CreatedTantrumEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp173CreatedTantrumEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }

    public class Scp173SnappingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp173SnappingEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp173SnappedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp173SnappedEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
    }

    public class Scp173TeleportingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp173TeleportingEventArgs(Player player, Vector3 position) =>
            (Player, Position) = (player, position);
        public Player Player { get; }
        public Vector3 Position { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp173TeleportedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp173TeleportedEventArgs(Player player, Vector3 position) =>
            (Player, Position) = (player, position);
        public Player Player { get; }
        public Vector3 Position { get; }
    }
}
