extern alias sdk;
using PlayerRoles;
using SdkRound = sdk::SLForge.SDK.World.Round;
using SdkServer = sdk::SLForge.SDK.World.Server;
using Time = UnityEngine.Time;

namespace LabApi.Features.Wrappers;

public static class Round
{
    private static sdk::SLForge.SDK.World.RoundSnapshot _state;

    // While the server cannot be asked, as of the last frame.
    internal static sdk::SLForge.SDK.World.RoundSnapshot State =>
        ServerTurn.IsOpen ? _state = SdkRound.State : _state;

    private static RoundDetails Details => RoundDetails.One.Now;
    private static void Set(string field, object value) => GameWorld.Do(new { Op = "set_round", Field = field, Value = value });

    public static bool IsRoundStarted => State.IsStarted;
    public static bool IsRoundEnded => IsRoundStarted && State.IsSummaryActive;
    public static bool IsRoundInProgress => IsRoundStarted && !IsRoundEnded;
    public static TimeSpan Duration => TimeSpan.FromSeconds(State.ElapsedSeconds ?? 0);

    /// <summary>A locked round does not end.</summary>
    public static bool IsLocked { get => State.IsLocked; set => ServerTurn.Do(() => SdkRound.TrySetLocked(value)); }
    /// <summary>A locked lobby does not start the round.</summary>
    public static bool IsLobbyLocked { get => Details.LobbyLocked; set => Set("lobby_locked", value); }
    /// <summary>Added to the number of targets that SCPs see.</summary>
    public static int ExtraTargets { get => Details.ExtraTargets; set => Set("extra_targets", value); }
    public static int ScpTargetsAmount => Details.Targets;
    public static int KilledBySCPs { get => Details.ScpKills; set => Set("scp_kills", value); }
    public static int EscapedClassD { get => Details.EscapedClassDs; set => Set("escaped_class_ds", value); }
    public static int EscapedScientists { get => Details.EscapedScientists; set => Set("escaped_scientists", value); }
    public static int SurvivingSCPs => Player.List.Count(player => player.IsSCP && player.Role != RoleTypeId.Scp0492);

    public static void Start() => ServerTurn.Do(() => SdkRound.TryForceStart());
    public static void Restart() => Server.RunCommand("roundrestart");
    public static void RestartSilently() => Restart();
}

public static class Server
{
    public static ushort Port { get; internal set; }

    /// <summary>As in <c>config_gameplay.txt</c>. Plugins cannot change it here.</summary>
    public static int MaxPlayers => SdkServer.MaxPlayers;
    public static int PlayerCount => Player.Count;
    public static Player? Host => Player.Host;

    /// <summary>Frames a second of the plugins, 60 at most. The server itself may do more.</summary>
    public static double Tps => Time.smoothDeltaTime > 0 ? Math.Round(1 / Time.smoothDeltaTime) : 0;

    /// <summary>Until the server starts again.</summary>
    public static bool FriendlyFire
    {
        get => RoundDetails.One.Now.FriendlyFire;
        set => GameWorld.Do(new { Op = "set_round", Field = "friendly_fire", Value = value });
    }

    /// <summary>As <see cref="ServerConsole.EnterCommand"/>.</summary>
    public static string RunCommand(string command, CommandSender? sender = null) => ServerConsole.EnterCommand(command, sender);

    /// <summary>The round ends and the server starts again.</summary>
    public static void Restart() => RunCommand("softrestart");
    public static void Shutdown() => RunCommand("stop");

    public static void SendBroadcast(string message, ushort duration, Broadcast.BroadcastFlags type = Broadcast.BroadcastFlags.Normal, bool shouldClearPrevious = false)
    {
        if (shouldClearPrevious)
            ClearBroadcasts();
        if (!string.IsNullOrWhiteSpace(message))
            ServerTurn.Do(() => sdk::SLForge.SDK.World.Broadcasts.TrySend(message, duration, (sdk::SLForge.SDK.World.BroadcastFlags)type));
    }
    public static void SendBroadcast(Player player, string message, ushort duration, Broadcast.BroadcastFlags type = Broadcast.BroadcastFlags.Normal, bool shouldClearPrevious = false) =>
        player.SendBroadcast(message, duration, type, shouldClearPrevious);

    public static void ClearBroadcasts() => RunCommand("clearbroadcasts");
    public static void ClearBroadcasts(Player player) => player.ClearBroadcasts();

    public static bool KickPlayer(Player player, string reason)
    {
        if (player.IsDestroyed || !player.IsPlayer)
            return false;
        ServerTurn.Do(() => SdkServer.TryDisconnect(player.Sdk.ConnectionId, reason));
        return true;
    }
    /// <summary>The issuer is not told to anybody.</summary>
    public static bool KickPlayer(Player player, Player issuer, string reason) => KickPlayer(player, reason);

    // Bans go the way of the console's commands, so they are in the log, and in the list once the frame is over.

    /// <param name="duration">In seconds.</param>
    public static bool BanPlayer(Player player, string reason, long duration)
    {
        if (player.IsDestroyed || !player.IsPlayer || duration <= 0)
            return false;
        RunCommand($"ban {player.PlayerId} {duration}s {reason}");
        return true;
    }
    /// <inheritdoc cref="BanPlayer(Player, string, long)"/>
    public static bool BanPlayer(Player player, Player issuer, string reason, long duration) => BanPlayer(player, reason, duration);

    /// <inheritdoc cref="BanPlayer(Player, string, long)"/>
    public static bool BanUserId(string userId, string reason, long duration, string bannedPlayerNickname = "UnknownName") =>
        userId.Contains('@') && BanOffline(userId, reason, duration);
    /// <inheritdoc cref="BanPlayer(Player, string, long)"/>
    public static bool BanUserId(string userId, Player? issuer, string reason, long duration, string bannedPlayerNickname = "UnknownName") =>
        BanUserId(userId, reason, duration, bannedPlayerNickname);
    /// <inheritdoc cref="BanPlayer(Player, string, long)"/>
    public static bool BanIpAddress(string ipAddress, string reason, long duration, string bannedPlayerNickname = "UnknownName") =>
        System.Net.IPAddress.TryParse(ipAddress, out _) && BanOffline(ipAddress, reason, duration);
    /// <inheritdoc cref="BanPlayer(Player, string, long)"/>
    public static bool BanIpAddress(string ipAddress, Player? issuer, string reason, long duration, string bannedPlayerNickname = "UnknownName") =>
        BanIpAddress(ipAddress, reason, duration, bannedPlayerNickname);

    public static bool UnbanUserId(string userId) => Unban("id", userId);
    public static bool UnbanIpAddress(string ipAddress) => Unban("ip", ipAddress);

    private static bool BanOffline(string who, string reason, long duration)
    {
        if (!IsOneWord(who) || duration <= 0)
            return false;
        RunCommand($"offlineban {who} {duration}s {(string.IsNullOrWhiteSpace(reason) ? "-" : reason)}");
        return true;
    }

    private static bool Unban(string kind, string who)
    {
        if (!IsOneWord(who))
            return false;
        RunCommand($"unban {kind} {who}");
        return true;
    }

    /// <summary>It would become more than one argument of the command.</summary>
    private static bool IsOneWord(string text) => text.Length > 0 && !text.Any(char.IsWhiteSpace);
}
