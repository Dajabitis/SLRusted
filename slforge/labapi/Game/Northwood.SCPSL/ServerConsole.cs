extern alias sdk;
using PlayerRoles;
using UnityEngine;
using SdkServer = sdk::SLForge.SDK.World.Server;

[Flags]
public enum PlayerPermissions : ulong
{
    KickingAndShortTermBanning = 1, BanningUpToDay = 1 << 1, LongTermBanning = 1 << 2, ForceclassSelf = 1 << 3,
    ForceclassToSpectator = 1 << 4, ForceclassWithoutRestrictions = 1 << 5, GivingItems = 1 << 6, WarheadEvents = 1 << 7,
    RespawnEvents = 1 << 8, RoundEvents = 1 << 9, SetGroup = 1 << 10, GameplayData = 1 << 11, Overwatch = 1 << 12,
    FacilityManagement = 1 << 13, PlayersManagement = 1 << 14, PermissionsManagement = 1 << 15,
    ServerConsoleCommands = 1 << 16, ViewHiddenBadges = 1 << 17, ServerConfigs = 1 << 18, Broadcasting = 1 << 19,
    PlayerSensitiveDataAccess = 1 << 20, Noclip = 1 << 21, AFKImmunity = 1 << 22, AdminChat = 1 << 23,
    ViewHiddenGlobalBadges = 1 << 24, Announcer = 1 << 25, Effects = 1 << 26, FriendlyFireDetectorImmunity = 1 << 27,
    FriendlyFireDetectorTempDisable = 1 << 28, ServerLogLiveFeed = 1 << 29, ExecuteAs = 1 << 30, Vanish = 1UL << 31,
}

public class PermissionsHandler
{
    private PermissionsHandler() { }

    public static bool IsPermitted(ulong permissions, ulong check) => (permissions & check) != 0;
    public static bool IsPermitted(ulong permissions, PlayerPermissions check) => IsPermitted(permissions, (ulong)check);
    /// <summary>One of them is enough. Asking for nothing is always permitted.</summary>
    public static bool IsPermitted(ulong permissions, PlayerPermissions[]? check) =>
        check is null or [] || check.Any(one => IsPermitted(permissions, one));
}

/// <summary>What a player may do. The fields are up to date a few times a second; writing them changes nothing.</summary>
public class ServerRoles : Mirror.NetworkBehaviour
{
    private readonly ReferenceHub _hub;

    internal ServerRoles(ReferenceHub hub) => _hub = hub;

    public ulong Permissions;
    public bool RemoteAdmin;

    public bool IsInOverwatch
    {
        get => _hub.GetRoleId() == RoleTypeId.Overwatch;
        set
        {
            if (value != IsInOverwatch)
                _hub.roleManager.ServerSetRole(value ? RoleTypeId.Overwatch : RoleTypeId.Spectator, RoleChangeReason.RemoteAdmin);
        }
    }
}

public class ServerConsole : MonoBehaviour
{
    private ServerConsole() { }

    /// <summary>The console, which the bridge knows.</summary>
    internal static Action<string> Print = _ => { };

    public static readonly ServerConsoleSender Scs = new();

    /// <summary>
    /// Runs a command of the server console right after this frame. Its answer goes to the console, so
    /// what comes back is empty.
    /// </summary>
    public static string EnterCommand(string cmds, CommandSender? sender = null)
    {
        if (!string.IsNullOrWhiteSpace(cmds))
            ServerTurn.Do(() => SdkServer.TryRunCommand(cmds.ReplaceLineEndings(" ")));
        return string.Empty;
    }

    public static void AddLog(string q, ConsoleColor color = ConsoleColor.Gray, bool hideFromOutputs = false) => Print(q);
}
