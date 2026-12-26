using System.Runtime.CompilerServices;
using CommandSystem;
using PlayerRoles;
using PlayerStatsSystem;

// Methods that the server calls when a plugin has patched them. A patch that keeps one from running
// stops what it stands for.

/// <summary>Marks a method that the server really calls, so that a patch of it does something.</summary>
[AttributeUsage(AttributeTargets.Method)]
internal sealed class ServerCallsAttribute : Attribute;

internal static class ServerCall
{
    private static string? _expected;
    private static bool _ran;

    /// <summary>Calls such a method. False when a patch did not let it run.</summary>
    public static bool Runs(string name, Action call)
    {
        (_expected, _ran) = (name, false);
        try { call(); }
        finally { _expected = null; }
        return _ran;
    }

    /// <summary>In the method itself: whether the server calls it, and not a plugin.</summary>
    public static bool IsIt([CallerMemberName] string name = "")
    {
        if (_expected != name)
            return false;
        (_expected, _ran) = (null, true);
        return true;
    }

    /// <summary>Such a method must stay a call, or a patch of it would come too late.</summary>
    public const MethodImplOptions Kept = MethodImplOptions.NoInlining;

    /// <summary>The whole body of a method that only stands for something.</summary>
    /// <param name="instead">What a plugin can use to do it.</param>
    public static bool Is(string? instead = null, [CallerMemberName] string name = "") => IsIt(name) ? true
        : throw new NotSupportedException(instead is null ? $"Plugins cannot call {name} yet" : $"Use {instead} instead of {name}");

    public static void Here(string? instead = null, [CallerMemberName] string name = "") => Is(instead, name);
}

public static class BanPlayer
{
    [ServerCalls]
    public static bool KickUser(ReferenceHub target, ICommandSender issuer, string reason) =>
        ServerCall.IsIt() ? true : throw new NotSupportedException("Plugins cannot kick players yet");

    [ServerCalls]
    public static bool BanUser(ReferenceHub target, ICommandSender issuer, string reason, long duration) =>
        ServerCall.IsIt() ? true : throw new NotSupportedException("Plugins cannot ban players yet");
}

namespace PlayerStatsSystem
{
    public class PlayerStats : Mirror.NetworkBehaviour
    {
        private readonly HealthStat _health;

        internal PlayerStats(ReferenceHub hub) => _health = new HealthStat(hub);

        /// <summary>Only <see cref="HealthStat"/>.</summary>
        public T GetModule<T>() where T : StatBase =>
            _health as T ?? throw new NotSupportedException($"The bridge does not have {typeof(T).Name} yet");

        /// <summary>For the server's own hits. Plugins use LabAPI's <c>Player.Damage</c>.</summary>
        [ServerCalls]
        public bool DealDamage(DamageHandlerBase handler) =>
            ServerCall.IsIt() ? true : throw new NotSupportedException("Use Player.Damage of LabAPI to hurt somebody");

        /// <summary>For a player who has no health left.</summary>
        [ServerCalls, MethodImpl(ServerCall.Kept)]
        public bool KillPlayer(DamageHandlerBase handler) => ServerCall.Is("Player.Kill of LabAPI");
    }
}

namespace PlayerRoles
{
    public class PlayerRoleManager : Mirror.NetworkBehaviour
    {
        private readonly ReferenceHub _hub;

        internal PlayerRoleManager(ReferenceHub hub) => _hub = hub;

        /// <summary>The same object until the player gets another role.</summary>
        public PlayerRoleBase CurrentRole
        {
            get
            {
                RoleTypeId role = _hub.GetRoleId();
                return field is { } known && known.RoleTypeId == role ? known : field = PlayerRoleBase.Of(role, _hub);
            }
        }

        /// <summary>LabAPI's way to set a role.</summary>
        internal static Action<ReferenceHub, RoleTypeId, RoleChangeReason, RoleSpawnFlags> Set = (_, _, _, _) => { };

        /// <summary>What a patch has left of the role that the server is about to give.</summary>
        internal (RoleTypeId Role, RoleSpawnFlags Flags) Asked { get; private set; }

        [ServerCalls]
        public void ServerSetRole(RoleTypeId newRole, RoleChangeReason reason, RoleSpawnFlags spawnFlags = RoleSpawnFlags.All,
            Action<PlayerRoleBase>? beforeSendAction = null)
        {
            if (ServerCall.IsIt())
                Asked = (newRole, spawnFlags);
            else
                Set(_hub, newRole, reason, spawnFlags);
        }
    }
}

namespace Respawning.Waves
{
    public interface IAnnouncedWave;

    /// <summary>Only whose wave it is.</summary>
    public abstract class SpawnableWaveBase
    {
        private protected SpawnableWaveBase(Faction faction) => TargetFaction = faction;
        public virtual Faction TargetFaction { get; }
    }

    internal sealed class AnnouncedWave(Faction faction) : SpawnableWaveBase(faction), IAnnouncedWave;
}

namespace Cassie
{
    public readonly struct CassieTtsPayload
    {
        public readonly string Content;
        internal CassieTtsPayload(string content) => Content = content;
    }

    public class CassieAnnouncement
    {
        internal CassieAnnouncement(CassieTtsPayload payload) => Payload = payload;

        internal static CassieAnnouncement Of(string content, int faction) => faction < 0
            ? new CassieAnnouncement(new(content))
            : new CassieWaveAnnouncement(new Respawning.Waves.AnnouncedWave((Faction)faction), new(content));

        /// <summary>Changing it changes nothing: the server has made its text already.</summary>
        public CassieTtsPayload Payload;

        /// <summary>A frame after it has started.</summary>
        [ServerCalls]
        public virtual void OnStartedPlaying() { }
    }

    public class CassieWaveAnnouncement : CassieAnnouncement
    {
        internal CassieWaveAnnouncement(Respawning.Waves.IAnnouncedWave wave, CassieTtsPayload payload) : base(payload) => Wave = wave;
        public readonly Respawning.Waves.IAnnouncedWave Wave;
    }
}

namespace PlayerRoles.PlayableScps.Scp939
{
    public enum Scp939LungeState : byte { None, Triggered, LandHit, LandRegular, LandHarsh }
}
