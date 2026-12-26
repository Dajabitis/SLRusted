using LabApi.Features.Wrappers;

namespace LabApi.Events.Arguments.Scp3114Events
{
    using Interfaces;

    public class Scp3114DisguisingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp3114DisguisingEventArgs(Player player) => Player = player;
        public Player Player { get; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>When it starts to put the disguise on.</summary>
    public class Scp3114DisguisedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp3114DisguisedEventArgs(Player player) => Player = player;
        public Player Player { get; }
    }

    /// <summary>Not when a disguise runs out.</summary>
    public class Scp3114RevealingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp3114RevealingEventArgs(Player player, bool forced) =>
            (Player, Forced) = (player, forced);
        public Player Player { get; }
        public bool Forced { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp3114RevealedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp3114RevealedEventArgs(Player player, bool forced) =>
            (Player, Forced) = (player, forced);
        public Player Player { get; }
        public bool Forced { get; }
    }

    public class Scp3114StrangleStartingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp3114StrangleStartingEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp3114StrangleStartedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp3114StrangleStartedEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
    }

    public class Scp3114StartingDanceEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp3114StartingDanceEventArgs(Player player, byte danceId) =>
            (Player, DanceId) = (player, danceId);
        public Player Player { get; }
        public byte DanceId { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp3114StartedDanceEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp3114StartedDanceEventArgs(Player player, byte danceId) =>
            (Player, DanceId) = (player, danceId);
        public Player Player { get; }
        public byte DanceId { get; }
    }
}
