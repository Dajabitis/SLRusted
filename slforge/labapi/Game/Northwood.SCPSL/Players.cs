extern alias sdk;
using CommandSystem;
using InventorySystem;
using Mirror;
using SdkPlayer = sdk::SLForge.SDK.Features.Players.Player;

/// <summary>The game's object of a player. Only its identity is here; use LabAPI's <c>Player</c>.</summary>
public sealed class ReferenceHub : NetworkBehaviour, IEquatable<ReferenceHub>
{
    internal ReferenceHub(SdkPlayer player)
    {
        Player = player;
        netId = player.NetId;
        connectionToClient = new NetworkConnectionToClient(player.ConnectionId);
        playerEffectsController = new PlayerEffectsController(this);
    }

    internal SdkPlayer Player { get; }

    public Inventory inventory = new();
    public PlayerEffectsController playerEffectsController;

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

public static class CollectionExtensions
{
    public static T At<T>(this ArraySegment<T> segment, int index) => segment[index];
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
