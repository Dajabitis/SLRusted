using LabApi.Features.Wrappers;

namespace LabApi.Events.Arguments.PlayerEvents
{
    using Interfaces;

    /// <summary>Only for players who may use it.</summary>
    public class PlayerTogglingNoclipEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerTogglingNoclipEventArgs(Player player, bool newNoclipState) =>
            (Player, NewNoclipState) = (player, newNoclipState);
        public Player Player { get; }
        public bool NewNoclipState { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerToggledNoclipEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerToggledNoclipEventArgs(Player player, bool isNoclipping) =>
            (Player, IsNoclipping) = (player, isNoclipping);
        public Player Player { get; }
        public bool IsNoclipping { get; }
    }

    /// <summary>Of the Remote Admin and the console.</summary>
    /// <summary>A report to the staff of this server.</summary>
    public class PlayerReportingPlayerEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerReportingPlayerEventArgs(Player player, Player target, string reason) =>
            (Player, Target, Reason) = (player, target, reason);
        public Player Player { get; }
        public Player Target { get; }
        public string Reason { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerReportedPlayerEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerReportedPlayerEventArgs(Player player, Player target, string reason) =>
            (Player, Target, Reason) = (player, target, reason);
        public Player Player { get; }
        public Player Target { get; }
        public string Reason { get; }
    }

    /// <summary>A report to Northwood.</summary>
    public class PlayerReportingCheaterEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerReportingCheaterEventArgs(Player player, Player target, string reason) =>
            (Player, Target, Reason) = (player, target, reason);
        public Player Player { get; }
        public Player Target { get; }
        public string Reason { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerReportedCheaterEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerReportedCheaterEventArgs(Player player, Player target, string reason) =>
            (Player, Target, Reason) = (player, target, reason);
        public Player Player { get; }
        public Player Target { get; }
        public string Reason { get; }
    }

    public class PlayerKickingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerKickingEventArgs(Player player, Player? issuer, string reason) =>
            (Player, Issuer, Reason) = (player, issuer, reason);
        public Player Player { get; }
        public Player? Issuer { get; }
        public string Reason { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerKickedEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerKickedEventArgs(Player player, Player? issuer, string reason) =>
            (Player, Issuer, Reason) = (player, issuer, reason);
        public Player Player { get; }
        public Player? Issuer { get; }
        public string Reason { get; }
    }

    /// <summary>The duration is in seconds. Not for players who are not there.</summary>
    public class PlayerBanningEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerBanningEventArgs(Player? player, string playerId, Player? issuer, string reason, long duration) =>
            (Player, PlayerId, Issuer, Reason, Duration) = (player, playerId, issuer, reason, duration);
        public Player? Player { get; }
        public string PlayerId { get; }
        public Player? Issuer { get; }
        public string Reason { get; set; }
        public long Duration { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerBannedEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerBannedEventArgs(Player? player, string playerId, Player? issuer, string reason, long duration) =>
            (Player, PlayerId, Issuer, Reason, Duration) = (player, playerId, issuer, reason, duration);
        public Player? Player { get; }
        public string PlayerId { get; }
        public Player? Issuer { get; }
        public string Reason { get; }
        public long Duration { get; }
    }

    public class PlayerMutingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerMutingEventArgs(Player player, Player? issuer, bool isIntercom) =>
            (Player, Issuer, IsIntercom) = (player, issuer, isIntercom);
        public Player Player { get; }
        public Player? Issuer { get; }
        public bool IsIntercom { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerMutedEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerMutedEventArgs(Player player, Player? issuer, bool isIntercom) =>
            (Player, Issuer, IsIntercom) = (player, issuer, isIntercom);
        public Player Player { get; }
        public Player? Issuer { get; }
        public bool IsIntercom { get; }
    }

    public class PlayerUnmutingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal PlayerUnmutingEventArgs(Player player, Player? issuer, bool isIntercom) =>
            (Player, Issuer, IsIntercom) = (player, issuer, isIntercom);
        public Player Player { get; }
        public Player? Issuer { get; }
        public bool IsIntercom { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class PlayerUnmutedEventArgs : EventArgs, IPlayerEvent
    {
        internal PlayerUnmutedEventArgs(Player player, Player? issuer, bool isIntercom) =>
            (Player, Issuer, IsIntercom) = (player, issuer, isIntercom);
        public Player Player { get; }
        public Player? Issuer { get; }
        public bool IsIntercom { get; }
    }
}
