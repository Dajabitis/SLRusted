namespace SLForge.SDK.Plugin;

/// <summary>
/// One built-in Remote Admin permission. Names match sl-admin PERMISSION_NAMES;
/// only the server resolves bits and evaluates the sender's effective grants.
/// The default value has no name and is rejected by command registration.
/// </summary>
public readonly record struct AdminPermission
{
    static readonly AdminPermission[] Definitions =
    [
        new(nameof(KickingAndShortTermBanning)),
        new(nameof(BanningUpToDay)),
        new(nameof(LongTermBanning)),
        new(nameof(ForceclassSelf)),
        new(nameof(ForceclassToSpectator)),
        new(nameof(ForceclassWithoutRestrictions)),
        new(nameof(GivingItems)),
        new(nameof(WarheadEvents)),
        new(nameof(RespawnEvents)),
        new(nameof(RoundEvents)),
        new(nameof(SetGroup)),
        new(nameof(GameplayData)),
        new(nameof(Overwatch)),
        new(nameof(FacilityManagement)),
        new(nameof(PlayersManagement)),
        new(nameof(PermissionsManagement)),
        new(nameof(ServerConsoleCommands)),
        new(nameof(ViewHiddenBadges)),
        new(nameof(ServerConfigs)),
        new(nameof(Broadcasting)),
        new(nameof(PlayerSensitiveDataAccess)),
        new(nameof(Noclip)),
        new(nameof(AFKImmunity)),
        new(nameof(AdminChat)),
        new(nameof(ViewHiddenGlobalBadges)),
        new(nameof(Announcer)),
        new(nameof(Effects)),
        new(nameof(FriendlyFireDetectorImmunity)),
        new(nameof(FriendlyFireDetectorTempDisable)),
        new(nameof(ServerLogLiveFeed)),
        new(nameof(ExecuteAs)),
        new(nameof(Vanish)),
    ];

    static readonly IReadOnlyList<AdminPermission> AllDefinitions = Array.AsReadOnly(Definitions);
    static readonly Dictionary<string, AdminPermission> ByName = CreateLookup();

    private AdminPermission(string name) => Name = name;

    static Dictionary<string, AdminPermission> CreateLookup()
    {
        var lookup = new Dictionary<string, AdminPermission>(Definitions.Length, StringComparer.OrdinalIgnoreCase);
        foreach (var permission in Definitions) lookup.Add(permission.Name!, permission);
        return lookup;
    }

    /// <summary>Canonical sl-admin name, or null for the default value.</summary>
    public string? Name { get; }

    /// <summary>Every built-in permission in sl-admin declaration order.</summary>
    public static IReadOnlyList<AdminPermission> All => AllDefinitions;

    /// <summary>Parses a built-in permission name, matched ASCII-case-insensitively.</summary>
    public static bool TryParse(string? name, out AdminPermission permission)
    {
        if (name is not null && name.All(static c => c <= 0x7F))
            return ByName.TryGetValue(name, out permission);
        permission = default;
        return false;
    }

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
    static string RequiredName(AdminPermission permission) => permission.Name
        ?? throw new ArgumentException("An admin command requires a permission.", nameof(permission));

    /// <summary>
    /// Registers one permission-gated command and aliases for this plugin generation.
    /// The host checks the same permission on every command surface before dispatch.
    /// The handler can inspect arguments and return a reply. Queue owner work for
    /// capabilities the active host offers, or use <see cref="RegisterQueuedAdmin"/>
    /// to queue it for you and report only that it was accepted.
    /// </summary>
    public static IDisposable RegisterAdmin(this IPluginCommands commands, string name,
        AdminPermission permission, Func<PluginCommandContext, string?> handler, params string[] aliases)
    {
        ArgumentNullException.ThrowIfNull(commands);
        return commands.Register(name, aliases, handler, RequiredName(permission));
    }

    /// <summary>
    /// Registers a permission-gated command whose handler runs in the plugin's
    /// owner queue. "Queued." acknowledges admission, not execution. A queued
    /// handler can use only the capabilities the active host offers: Named's live
    /// sender API or Greenfield's <see cref="PluginCommandContext.TryGetScopedSenderIdentity"/>
    /// for a copied identity. The context is immutable to the plugin.
    /// </summary>
    public static IDisposable RegisterQueuedAdmin(this IPluginCommands commands, string name,
        AdminPermission permission, Action<PluginCommandContext> handler, params string[] aliases)
    {
        ArgumentNullException.ThrowIfNull(commands);
        return commands.RegisterQueued(name, aliases, handler, RequiredName(permission));
    }

    /// <summary>
    /// Registers a command callable by every sender, including the client console.
    /// Prefer <see cref="RegisterAdmin"/> or <see cref="RegisterPublic"/> so the
    /// intent to leave a command ungated is explicit.
    /// </summary>
    public static IDisposable RegisterPublic(this IPluginCommands commands, string name,
        Func<PluginCommandContext, string?> handler, params string[] aliases)
    {
        ArgumentNullException.ThrowIfNull(commands);
        return commands.Register(name, aliases, handler);
    }

    /// <summary>
    /// Registers an ungated command whose handler runs in the plugin's owner queue.
    /// See <see cref="RegisterQueuedAdmin"/> for the queueing contract.
    /// </summary>
    public static IDisposable RegisterPublicQueued(this IPluginCommands commands, string name,
        Action<PluginCommandContext> handler, params string[] aliases)
    {
        ArgumentNullException.ThrowIfNull(commands);
        return commands.RegisterQueued(name, aliases, handler, permission: null);
    }
}
