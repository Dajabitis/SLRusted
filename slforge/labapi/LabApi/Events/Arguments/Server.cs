using Cassie;
using LabApi.Features.Wrappers;
using UnityEngine;

namespace LabApi.Events.Arguments.ServerEvents
{
    using Interfaces;

    public class RoundEndedEventArgs : EventArgs
    {
        internal RoundEndedEventArgs(RoundSummary.LeadingTeam team) => LeadingTeam = team;
        public RoundSummary.LeadingTeam LeadingTeam { get; }
    }

    /// <summary>A refused projectile is gone, while the game leaves it lying there.</summary>
    public class ProjectileExplodingEventArgs : EventArgs, Interfaces.IPlayerEvent, Interfaces.ICancellableEvent
    {
        internal ProjectileExplodingEventArgs(Player? player, TimedGrenadeProjectile grenade) => (Player, TimedGrenade) = (player, grenade);
        public Player? Player { get; }
        public TimedGrenadeProjectile TimedGrenade { get; }
        public TimedGrenadeProjectile Grenade => TimedGrenade;
        public Vector3 Position => TimedGrenade.Position;
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>Refused, it is asked again as long as the round could end.</summary>
    public class RoundEndingEventArgs : EventArgs, ICancellableEvent
    {
        internal RoundEndingEventArgs(RoundSummary.LeadingTeam leadingTeam) => LeadingTeam = leadingTeam;
        public RoundSummary.LeadingTeam LeadingTeam { get; set; }
        public bool IsAllowed { get; set; } = true;
    }

    /// <summary>Before the server has chosen the roles.</summary>
    public class WaveRespawningEventArgs : EventArgs, ICancellableEvent
    {
        internal WaveRespawningEventArgs(RespawnWave wave) => Wave = wave;
        public RespawnWave Wave { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class WaveRespawnedEventArgs : EventArgs
    {
        internal WaveRespawnedEventArgs(RespawnWave wave, IReadOnlyList<Player> players) =>
            (Wave, Players) = (wave, players);
        public RespawnWave Wave { get; }
        public IReadOnlyList<Player> Players { get; }
    }

    public class ProjectileExplodedEventArgs : EventArgs, IPlayerEvent
    {
        internal ProjectileExplodedEventArgs(TimedGrenadeProjectile timedGrenade, Player? player) =>
            (TimedGrenade, Player) = (timedGrenade, player);
        public TimedGrenadeProjectile TimedGrenade { get; }
        public Player? Player { get; }
        public Vector3 Position => TimedGrenade.Position;
        public TimedGrenadeProjectile Projectile => TimedGrenade;
    }

    public class LczDecontaminationAnnouncedEventArgs : EventArgs
    {
        internal LczDecontaminationAnnouncedEventArgs(int phase) => Phase = phase;
        public int Phase { get; }
    }

    public class GeneratorActivatedEventArgs : EventArgs
    {
        internal GeneratorActivatedEventArgs(Generator generator) => Generator = generator;
        public Generator Generator { get; }
    }

    /// <summary>Its text is final. Refused, nobody hears it.</summary>
    public class CassiePlayingAnnouncementEventArgs : EventArgs, ICancellableEvent
    {
        internal CassiePlayingAnnouncementEventArgs(CassieAnnouncement announcement) => Announcement = announcement;
        public CassieAnnouncement Announcement { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class CassiePlayedAnnouncementEventArgs : EventArgs
    {
        internal CassiePlayedAnnouncementEventArgs(CassieAnnouncement announcement) => Announcement = announcement;
        public CassieAnnouncement Announcement { get; }
    }
}

namespace LabApi.Events.Arguments.WarheadEvents
{
    using Interfaces;

    public class WarheadDetonatedEventArgs : EventArgs { internal WarheadDetonatedEventArgs() { } }

    /// <summary>The player is the server when nobody pressed the button.</summary>
    public class WarheadStartingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal WarheadStartingEventArgs(bool isAutomatic, Player? player) =>
            (IsAutomatic, Player) = (isAutomatic, player);
        public bool IsAutomatic { get; }
        public Player? Player { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class WarheadStartedEventArgs : EventArgs, IPlayerEvent
    {
        internal WarheadStartedEventArgs(bool isAutomatic, Player? player) =>
            (IsAutomatic, Player) = (isAutomatic, player);
        public bool IsAutomatic { get; }
        public Player? Player { get; }
    }

    public class WarheadStoppingEventArgs : EventArgs, IPlayerEvent, ICancellableEvent
    {
        internal WarheadStoppingEventArgs(Player? player) => Player = player;
        public Player? Player { get; }
        public bool IsAllowed { get; set; } = true;
    }

    public class WarheadStoppedEventArgs : EventArgs, IPlayerEvent
    {
        internal WarheadStoppedEventArgs(Player? player) => Player = player;
        public Player? Player { get; }
    }
}
