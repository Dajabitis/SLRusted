using LabApi.Features.Wrappers;
using UnityEngine;

namespace LabApi.Events.Arguments.Scp106Events
{
    using Interfaces;

    public class Scp106AttackingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp106AttackingEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp106AttackedEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp106AttackedEventArgs(Player player, Player target) =>
            (Player, Target) = (player, target);
        public Player Player { get; }
        public Player Target { get; }
    }

    public class Scp106ChangingStalkModeEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp106ChangingStalkModeEventArgs(Player player, bool isStalkActive) =>
            (Player, IsStalkActive) = (player, isStalkActive);
        public Player Player { get; }
        public bool IsStalkActive { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp106ChangedStalkModeEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp106ChangedStalkModeEventArgs(Player player, bool isStalkActive) =>
            (Player, IsStalkActive) = (player, isStalkActive);
        public Player Player { get; }
        public bool IsStalkActive { get; }
    }

    public class Scp106UsingHunterAtlasEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal Scp106UsingHunterAtlasEventArgs(Player player, Vector3 destinationPosition) =>
            (Player, DestinationPosition) = (player, destinationPosition);
        public Player Player { get; }
        public Vector3 DestinationPosition { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class Scp106UsedHunterAtlasEventArgs : EventArgs, IPlayerEvent
    {
        internal Scp106UsedHunterAtlasEventArgs(Player player, Vector3 originalPosition) =>
            (Player, OriginalPosition) = (player, originalPosition);
        public Player Player { get; }
        public Vector3 OriginalPosition { get; }
    }
}
