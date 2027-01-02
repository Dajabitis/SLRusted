extern alias sdk;
using CommandSystem;
using InventorySystem;
using Mirror;
using PlayerRoles;
using System.Text.RegularExpressions;
using SdkPlayer = sdk::SLForge.SDK.Features.Players.Player;

/// <summary>The game's object of a player. Only its identity is here; use LabAPI's <c>Player</c>.</summary>
public sealed class ReferenceHub : NetworkBehaviour, IEquatable<ReferenceHub>
{
    internal ReferenceHub(SdkPlayer player)
    {
        Player = player;
        netId = player.NetId;
        connectionToClient = NetworkServer.Of(player.ConnectionId);
        playerStats = new PlayerStatsSystem.PlayerStats(this);
        serverRoles = new ServerRoles(this);
        playerEffectsController = new PlayerEffectsController(this);
        roleManager = new PlayerRoleManager(this);
    }

    internal SdkPlayer Player { get; }

    /// <summary>LabAPI's players. There is one object for each, so it cannot be made here.</summary>
    internal static Func<IEnumerable<ReferenceHub>> Everyone = () => [];
    /// <summary>The role LabAPI knows, which also answers while the server cannot be asked.</summary>
    internal static Func<ReferenceHub, PlayerRoles.RoleTypeId> RoleOf = _ => PlayerRoles.RoleTypeId.None;

    public static bool TryGetHub(NetworkConnection? connection, out ReferenceHub? hub) =>
        (hub = connection is null ? null : Everyone().FirstOrDefault(known => known.connectionToClient.connectionId == connection.connectionId)) is not null;
    public static bool TryGetHub(int playerId, out ReferenceHub? hub) => (hub = Everyone().FirstOrDefault(known => known.PlayerId == playerId)) is not null;

    public static bool TryGetHubNetID(uint netId, out ReferenceHub? hub) => (hub = Everyone().FirstOrDefault(known => known.netId == netId)) is not null;

    public static HashSet<ReferenceHub> AllHubs => [.. Everyone()];

    public Inventory inventory = new();
    public PlayerEffectsController playerEffectsController;
    public PlayerRoleManager roleManager;
    public PlayerStatsSystem.PlayerStats playerStats;
    public ServerRoles serverRoles;

    /// <summary>Ties it and its parts to the real player.</summary>
    internal void Follow(UnityEngine.IPlace place)
    {
        UnityEngine.Component[] parts = [this, inventory, playerEffectsController, roleManager, playerStats, serverRoles];
        foreach (UnityEngine.Component part in parts)
            part.Real = place;
    }

    public int PlayerId => Player.PlayerId;
    public NetworkConnectionToClient connectionToClient { get; }

    public static bool operator ==(ReferenceHub? left, ReferenceHub? right) => (UnityEngine.Object?)left == right;
    public static bool operator !=(ReferenceHub? left, ReferenceHub? right) => !(left == right);
    public bool Equals(ReferenceHub? other) => ReferenceEquals(this, other);
    public override bool Equals(object? other) => ReferenceEquals(this, other);
    public override int GetHashCode() => netId.GetHashCode();
}

public class Broadcast : NetworkBehaviour
{
    [Flags]
    public enum BroadcastFlags : byte { Normal = 0, Truncated = 1, AdminChat = 2 }

    internal Broadcast() { }
}

public abstract class CommandSender : ICommandSender
{
    public abstract string SenderId { get; }
    public abstract string Nickname { get; }
    public abstract ulong Permissions { get; }
    public abstract bool FullPermissions { get; }
    public virtual string LogName => Nickname;
    public abstract void Print(string text);
    public virtual void RaReply(string text, bool success, bool logToConsole, string overrideDisplay) => Print(text);
    public virtual void Respond(string message, bool success = true) => Print(message);
}

public class ServerConsoleSender : CommandSender
{
    public override string SenderId => "SERVER CONSOLE";
    public override string Nickname => "SERVER CONSOLE";
    public override ulong Permissions => ulong.MaxValue;
    public override bool FullPermissions => true;
    public override void Print(string text) => Console.WriteLine(text);
}

public static class RandomElement
{
    public static T RandomItem<T>(this T[] array) => array[UnityEngine.Random.Range(0, array.Length)];
    public static T RandomItem<T>(this List<T> list) => list[UnityEngine.Random.Range(0, list.Count)];
}

public enum ExplosionType { Grenade, SCP018, PinkCandy, Cola, Disruptor, Jailbird, Custom }

public static class CollectionExtensions
{
    public static T At<T>(this ArraySegment<T> segment, int index) => segment[index];
    public static bool Contains<T>(this T[] array, T obj) => Array.IndexOf(array, obj) >= 0;
    public static bool Contains(this string[] array, string str, StringComparison comparison = StringComparison.Ordinal) =>
        Array.Exists(array, item => string.Equals(item, str, comparison));
    public static bool Contains(this List<string> list, string str, StringComparison comparison = StringComparison.Ordinal) =>
        list.Exists(item => string.Equals(item, str, comparison));
}

public static class HitboxIdentity
{
    public static bool IsEnemy(ReferenceHub attacker, ReferenceHub victim) => IsEnemy(attacker.GetTeam(), victim.GetTeam());
    public static bool IsEnemy(RoleTypeId attackerRole, RoleTypeId victimRole) => IsEnemy(attackerRole.GetTeam(), victimRole.GetTeam());
    public static bool IsEnemy(Team attackerTeam, Team victimTeam) =>
        attackerTeam != Team.Dead && victimTeam != Team.Dead && attackerTeam.GetFaction() != victimTeam.GetFaction();
}

namespace Utils
{
    public static class RAUtils
    {
        /// <summary>Players by <c>1.2.3</c>, <c>Name.Other</c>, or <c>@Name.</c> and <c>@"Name with spaces".</c></summary>
        public static List<ReferenceHub>? ProcessPlayerIdOrNamesList(ArraySegment<string> args, int startindex, out string[]? newargs, bool keepEmptyEntries = false)
        {
            newargs = null;
            if (startindex < 0 || startindex >= args.Count)
                return null;
            StringSplitOptions split = keepEmptyEntries ? StringSplitOptions.None : StringSplitOptions.RemoveEmptyEntries;
            ReferenceHub[] everyone = [.. ReferenceHub.Everyone()];
            string text = string.Join(' ', args.Skip(startindex));
            if (text.StartsWith('@'))
            {
                List<ReferenceHub> named = [];
                text = Regex.Replace(text, @"@""(.*?)""\.|@([^\s.]+)\.", match =>
                {
                    string name = match.Groups[1].Success ? match.Groups[1].Value : match.Groups[2].Value;
                    ReferenceHub[] same = [.. everyone.Where(hub => hub.Player.Nickname == name)];
                    if (same.Length == 1)
                        named.Add(same[0]);
                    return string.Empty;
                });
                newargs = text.Split(' ', split);
                return [.. named.Distinct()];
            }

            string[] wanted = args[startindex].Split('.', StringSplitOptions.RemoveEmptyEntries);
            newargs = [.. args.Skip(startindex + 1)];
            return [.. wanted.SelectMany(who => everyone.Where(hub =>
                int.TryParse(who, out int id) ? hub.PlayerId == id : hub.Player.Nickname == who)).Distinct()];
        }
    }

    public static class ExplosionUtils
    {
        /// <summary>Always the blast of a frag grenade, as in the game; there the type only names the cause.</summary>
        public static void ServerExplode(ReferenceHub hub, ExplosionType explosionType) =>
            ServerTurn.Do(() => hub.Player.TryExplode());
    }
}

namespace RemoteAdmin
{
    public class PlayerCommandSender : CommandSender
    {
        private readonly ulong _permissions;

        internal PlayerCommandSender(ReferenceHub hub, ulong permissions) => (ReferenceHub, _permissions) = (hub, permissions);

        public readonly ReferenceHub ReferenceHub;
        public int PlayerId => ReferenceHub.PlayerId;
        public override string SenderId => ReferenceHub.Player.UserId ?? string.Empty;
        public override string Nickname => ReferenceHub.Player.Nickname;
        public override ulong Permissions => _permissions;
        public override bool FullPermissions => false;
        public override string LogName => $"{Nickname} ({SenderId})";
        public override void Print(string text) => ReferenceHub.Player.TrySendConsoleMessage(text);
    }
}

namespace CommandSystem
{
    /// <summary>Marks a command for the Remote Admin panel.</summary>
    public class RemoteAdminCommandHandler { private RemoteAdminCommandHandler() { } }
    /// <summary>Marks a command for the player's own console.</summary>
    public class ClientCommandHandler { private ClientCommandHandler() { } }
    /// <summary>Marks a command for the server console.</summary>
    public class GameConsoleCommandHandler { private GameConsoleCommandHandler() { } }
}
