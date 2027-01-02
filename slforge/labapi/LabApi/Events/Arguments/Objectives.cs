using LabApi.Features.Wrappers;
using PlayerRoles;

namespace LabApi.Events.Arguments.ServerEvents
{
    using Interfaces;

    /// <summary>The influence that a faction is about to have, not what it gains.</summary>
    public class ModifyingFactionInfluenceEventArgs : EventArgs, ICancellableEvent
    {
        internal ModifyingFactionInfluenceEventArgs(Faction faction, float influence) => (Faction, Influence) = (faction, influence);
        public Faction Faction { get; set; }
        public float Influence { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>Enough influence for another wave. A refused one is asked about again with the next influence.</summary>
    public class AchievingMilestoneEventArgs : EventArgs, ICancellableEvent
    {
        internal AchievingMilestoneEventArgs(Faction faction, int threshold, int milestoneIndex) =>
            (Faction, Threshold, MilestoneIndex) = (faction, threshold, milestoneIndex);
        public Faction Faction { get; }
        public int Threshold { get; }
        public int MilestoneIndex { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class AchievedMilestoneEventArgs : EventArgs
    {
        internal AchievedMilestoneEventArgs(Faction faction, int threshold, int milestoneIndex) =>
            (Faction, Threshold, MilestoneIndex) = (faction, threshold, milestoneIndex);
        public Faction Faction { get; }
        public int Threshold { get; }
        public int MilestoneIndex { get; }
    }
}

namespace LabApi.Events.Arguments.ObjectiveEvents
{
    using Interfaces;

    /// <summary>What an objective is worth.</summary>
    internal readonly record struct Reward(Player Player, Faction Faction, float Influence, float Time, bool IsShown);

    public abstract class ObjectiveCompletingBaseEventArgs : EventArgs, IPlayerEvent, ICancellableEvent, IObjectiveEvent
    {
        private readonly Player _player;

        private protected ObjectiveCompletingBaseEventArgs(Reward reward) =>
            (_player, Faction, InfluenceToGrant, TimeToGrant, SendToPlayers) = reward;

        /// <summary>Always who did it.</summary>
        public Player Player
        {
            get => _player;
            set
            {
                if (value != _player)
                    throw new NotSupportedException("The bridge cannot change who has completed an objective");
            }
        }

        public Faction Faction { get; set; }
        public float InfluenceToGrant { get; set; }
        /// <summary>In seconds, negative for a wave that comes earlier.</summary>
        public float TimeToGrant { get; set; }
        public bool SendToPlayers { get; set; }
        public bool IsAllowed { get; set; } = true;
        internal Reward Reward => new(_player, Faction, InfluenceToGrant, TimeToGrant, SendToPlayers);
    }

    public abstract class ObjectiveCompletedBaseEventArgs : EventArgs, IPlayerEvent, IObjectiveEvent
    {
        private protected ObjectiveCompletedBaseEventArgs(Reward reward) =>
            (Player, Faction, InfluenceToGrant, TimeToGrant, SendToPlayers) = reward;
        public Player Player { get; }
        public Faction Faction { get; }
        public float InfluenceToGrant { get; }
        public float TimeToGrant { get; }
        public bool SendToPlayers { get; }
    }

    public class EnemyKillingObjectiveEventArgs : ObjectiveCompletingBaseEventArgs
    {
        internal EnemyKillingObjectiveEventArgs(Reward reward, Player target) : base(reward) => Target = target;
        public Player Target { get; }
    }

    public class EnemyKilledObjectiveEventArgs : ObjectiveCompletedBaseEventArgs
    {
        internal EnemyKilledObjectiveEventArgs(Reward reward, Player target) : base(reward) => Target = target;
        public Player Target { get; }
    }

    public class ScpDamagingObjectiveEventArgs : ObjectiveCompletingBaseEventArgs
    {
        internal ScpDamagingObjectiveEventArgs(Reward reward, Player target) : base(reward) => Target = target;
        public Player Target { get; }
    }

    public class ScpDamagedObjectiveEventArgs : ObjectiveCompletedBaseEventArgs
    {
        internal ScpDamagedObjectiveEventArgs(Reward reward, Player target) : base(reward) => Target = target;
        public Player Target { get; }
    }

    public class EscapingObjectiveEventArgs : ObjectiveCompletingBaseEventArgs
    {
        internal EscapingObjectiveEventArgs(Reward reward, RoleTypeId oldRole, RoleTypeId newRole) : base(reward) => (OldRole, NewRole) = (oldRole, newRole);
        public RoleTypeId OldRole { get; }
        public RoleTypeId NewRole { get; }
    }

    public class EscapedObjectiveEventArgs : ObjectiveCompletedBaseEventArgs
    {
        internal EscapedObjectiveEventArgs(Reward reward, RoleTypeId oldRole, RoleTypeId newRole) : base(reward) => (OldRole, NewRole) = (oldRole, newRole);
        public RoleTypeId OldRole { get; }
        public RoleTypeId NewRole { get; }
    }

    public class GeneratorActivatingObjectiveEventArgs : ObjectiveCompletingBaseEventArgs
    {
        internal GeneratorActivatingObjectiveEventArgs(Reward reward, Generator generator) : base(reward) => Generator = generator;
        public Generator Generator { get; }
    }

    public class GeneratorActivatedObjectiveEventArgs : ObjectiveCompletedBaseEventArgs
    {
        internal GeneratorActivatedObjectiveEventArgs(Reward reward, Generator generator) : base(reward) => Generator = generator;
        public Generator Generator { get; }
    }

    public class ScpItemPickingObjectiveEventArgs : ObjectiveCompletingBaseEventArgs
    {
        internal ScpItemPickingObjectiveEventArgs(Reward reward, Item? item) : base(reward) => Item = item;
        /// <summary>Null when the player no longer has it.</summary>
        public Item? Item { get; }
    }

    public class ScpItemPickedObjectiveEventArgs : ObjectiveCompletedBaseEventArgs
    {
        internal ScpItemPickedObjectiveEventArgs(Reward reward, Item? item) : base(reward) => Item = item;
        /// <summary>Null when the player no longer has it.</summary>
        public Item? Item { get; }
    }
}
