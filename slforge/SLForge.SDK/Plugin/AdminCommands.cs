namespace SLForge.SDK.Plugin;

/// <summary>
/// One built-in Remote Admin permission. Names match sl-admin PERMISSION_NAMES;
/// only the server resolves bits and evaluates the sender's effective grants.
/// For string-based registration use IPluginCommands.Register directly.
/// </summary>
public readonly record struct AdminPermission
{
    private AdminPermission(string name) => Name = name;
    internal string? Name { get; }
    public override string ToString() => Name ?? string.Empty;

    public static AdminPermission KickingAndShortTermBanning => new(nameof(KickingAndShortTermBanning));
    public static AdminPermission BanningUpToDay => new(nameof(BanningUpToDay));
    public static AdminPermission LongTermBanning => new(nameof(LongTermBanning));
    public static AdminPermission ForceclassSelf => new(nameof(ForceclassSelf));
    public static AdminPermission ForceclassToSpectator => new(nameof(ForceclassToSpectator));
    public static AdminPermission ForceclassWithoutRestrictions => new(nameof(ForceclassWithoutRestrictions));
    public static AdminPermission GivingItems => new(nameof(GivingItems));
    public static AdminPermission WarheadEvents => new(nameof(WarheadEvents));
    public static AdminPermission RespawnEvents => new(nameof(RespawnEvents));
    public static AdminPermission RoundEvents => new(nameof(RoundEvents));
    public static AdminPermission SetGroup => new(nameof(SetGroup));
    public static AdminPermission GameplayData => new(nameof(GameplayData));
    public static AdminPermission Overwatch => new(nameof(Overwatch));
    public static AdminPermission FacilityManagement => new(nameof(FacilityManagement));
    public static AdminPermission PlayersManagement => new(nameof(PlayersManagement));
    public static AdminPermission PermissionsManagement => new(nameof(PermissionsManagement));
    public static AdminPermission ServerConsoleCommands => new(nameof(ServerConsoleCommands));
    public static AdminPermission ViewHiddenBadges => new(nameof(ViewHiddenBadges));
    public static AdminPermission ServerConfigs => new(nameof(ServerConfigs));
    public static AdminPermission Broadcasting => new(nameof(Broadcasting));
    public static AdminPermission PlayerSensitiveDataAccess => new(nameof(PlayerSensitiveDataAccess));
    public static AdminPermission Noclip => new(nameof(Noclip));
    public static AdminPermission AFKImmunity => new(nameof(AFKImmunity));
    public static AdminPermission AdminChat => new(nameof(AdminChat));
    public static AdminPermission ViewHiddenGlobalBadges => new(nameof(ViewHiddenGlobalBadges));
    public static AdminPermission Announcer => new(nameof(Announcer));
    public static AdminPermission Effects => new(nameof(Effects));
    public static AdminPermission FriendlyFireDetectorImmunity => new(nameof(FriendlyFireDetectorImmunity));
    public static AdminPermission FriendlyFireDetectorTempDisable => new(nameof(FriendlyFireDetectorTempDisable));
    public static AdminPermission ServerLogLiveFeed => new(nameof(ServerLogLiveFeed));
    public static AdminPermission ExecuteAs => new(nameof(ExecuteAs));
    public static AdminPermission Vanish => new(nameof(Vanish));
}

public static class AdminCommandExtensions
{
    /// <summary>
    /// Registers one permission-gated command and aliases for this plugin generation.
    /// The host checks the same permission on every command surface before dispatch.
    /// The handler can inspect arguments and return a reply; queue live game work
    /// with TryPostToOwner, and report only that it was queued.
    /// </summary>
    public static IDisposable RegisterAdmin(this IPluginCommands commands, string name,
        AdminPermission permission, Func<PluginCommandContext, string?> handler, params string[] aliases)
    {
        ArgumentNullException.ThrowIfNull(commands);
        if (permission.Name is not { } required)
            throw new ArgumentException("An admin command requires a permission.", nameof(permission));
        return commands.Register(name, aliases, handler, required);
    }
}
