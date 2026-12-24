using System.Diagnostics.CodeAnalysis;
using System.Runtime.ExceptionServices;
using SLForge.Host.Game;
using SLForge.Host.Loader;

namespace SLForge.Greenfield.Game;

internal enum GameOwnerStatus
{
    Ok = 0,
    UnknownOwner = 1,
    InvalidOutput = 2,
    BusyRetiring = 3,
    InternalError = 4,
    AlreadyBound = 5,
}

internal sealed class ManagedEventOwner
{
    [ThreadStatic] private static Dictionary<nint, ManagedEventOwner>? owners;

    private readonly GameHost? installedHost;
    private readonly NativePluginCost? costs;
    private readonly GameRouteOptions routes;
    private InstalledCapabilities? capabilities;
    private Func<string, PluginImageSource>? configuredPackageRecapture;
    private Action<string>? configuredPackageLoad;
    private bool starting;
    private bool startedEmpty;
    private bool stopping;

    private ManagedEventOwner(GameNotifications notifications, GameEventInterest? eventInterest,
        GameHost? installed, NativePluginCost? costs)
    {
        Notifications = notifications;
        EventInterest = eventInterest;
        installedHost = installed;
        routes = installed?.Routes ?? GameRouteOptions.None;
        this.costs = costs;
        starting = installed is not null;
    }

    internal GameNotifications Notifications { get; }
    internal GameEventInterest? EventInterest { get; }
    internal ManagedServiceRegistry? ManagedServices => installedHost?.ManagedServices;
    internal GamePolicyRegistry? Policies => installedHost?.Policies;
    internal bool ReadyForEvents => costs is null || costs.IsBound;
    private int depth;
    private bool closing;

    internal bool IsRouteEnabled(GameRouteOptions route) => (routes & route) != GameRouteOptions.None;

    /// <summary>True only when NextGen pre-damage activation succeeded on this host.</summary>
    internal bool NextGenBeforeDamageEnabled => installedHost?.NextGenBeforeDamage is not null;

    /// <summary>
    /// True only when NextGen pre-damage activated successfully, the post route was
    /// captured, and the dispatcher exists. This is exactly when a native AfterDamage
    /// report may be delivered.
    /// </summary>
    internal bool NextGenAfterDamageEnabled =>
        installedHost?.NextGenAfterDamage is not null && IsRouteEnabled(GameRouteOptions.AfterDamage);

    internal void RecordPolicyCost(string id, string operation, long started) => costs?.Record(id, operation, started);

    // Only the trusted native bootstrap issues IDs, from its never-reused process-wide issuer.
    // The integer is not a GCHandle. A managed lookup never interprets it as an address.
    // Borrow notification capabilities without taking over installed-host lifecycle.
    internal static void Attach(nint token, GameHost host)
    {
        ArgumentNullException.ThrowIfNull(host);
        Attach(token, host.Notifications, host.EventInterest, installed: null, costs: null);
    }

    internal static ManagedEventOwner BeginStart(nint token, GameHost host, NativePluginCost costs,
        InstalledCapabilities? capabilities = null)
    {
        var owner = Attach(token, host.Notifications, host.EventInterest, host, costs);
        owner.capabilities = capabilities;
        return owner;
    }

    private static ManagedEventOwner Attach(nint token, GameNotifications notifications, GameEventInterest? eventInterest,
        GameHost? installed, NativePluginCost? costs)
    {
        if (token == 0) throw new ArgumentOutOfRangeException(nameof(token));
        ArgumentNullException.ThrowIfNull(notifications);
        Dictionary<nint, ManagedEventOwner> local = owners ??= new();
        foreach (ManagedEventOwner item in local.Values)
            if (ReferenceEquals(item.Notifications, notifications))
                throw new InvalidOperationException("This event owner is already attached.");
        var owner = new ManagedEventOwner(notifications, eventInterest, installed, costs);
        if (!local.TryAdd(token, owner))
            throw new InvalidOperationException("The event token is already attached on this thread.");
        try { owner.EventInterest?.Attach(token); }
        catch
        {
            Remove(token);
            throw;
        }
        return owner;
    }

    internal static GameOwnerStatus Lookup(nint token, out ManagedEventOwner? owner)
    {
        owner = null;
        if (owners is null || !owners.TryGetValue(token, out var item))
            return GameOwnerStatus.UnknownOwner;
        if (item.starting || item.closing) return GameOwnerStatus.BusyRetiring;
        owner = item;
        return GameOwnerStatus.Ok;
    }

    internal static bool TryEnter(nint token, [NotNullWhen(true)] out ManagedEventOwner? owner)
    {
        if (Lookup(token, out owner) != GameOwnerStatus.Ok || owner is null || !owner.ReadyForEvents || owner.depth == int.MaxValue)
            return false;
        owner.depth++;
        return true;
    }

    // Decisions enter from the native owner, not from an existing managed callback or owner-command pump.
    internal static bool TryEnterBeforeRoleChange(nint token, [NotNullWhen(true)] out ManagedEventOwner? owner)
    {
        if (Lookup(token, out owner) != GameOwnerStatus.Ok || owner is null ||
            !owner.ReadyForEvents || owner.depth != 0 || !owner.IsRouteEnabled(GameRouteOptions.BeforeRoleChange))
            return false;
        owner.depth = 1;
        return true;
    }

    internal static GameOwnerStatus EnterOwnerWork(nint token, out ManagedEventOwner? owner, out OwnerWorkPump? pump)
    {
        pump = null;
        GameOwnerStatus status = Lookup(token, out owner);
        if (status != GameOwnerStatus.Ok) return status;
        if (owner!.installedHost is not { } host) return GameOwnerStatus.UnknownOwner;
        if (owner.depth != 0 || !owner.ReadyForEvents) return GameOwnerStatus.BusyRetiring;
        owner.depth = 1;
        pump = host.OwnerWork;
        return GameOwnerStatus.Ok;
    }

    internal static GameOwnerStatus EnterCommands(nint token, out ManagedEventOwner? owner,
        out GameCommandDispatcher? commands)
    {
        commands = null;
        GameOwnerStatus status = Lookup(token, out owner);
        if (status != GameOwnerStatus.Ok) return status;
        if (owner!.installedHost is not { } host) return GameOwnerStatus.UnknownOwner;
        if (owner.depth != 0 || !owner.ReadyForEvents) return GameOwnerStatus.BusyRetiring;
        owner.depth = 1;
        commands = host.Commands;
        return GameOwnerStatus.Ok;
    }

    internal static GameOwnerStatus EnterPluginLifecycle(nint token, out ManagedEventOwner? owner, out GameHost? host)
    {
        host = null;
        GameOwnerStatus status = Lookup(token, out owner);
        if (status != GameOwnerStatus.Ok) return status;
        if (owner!.installedHost is not { } installed) return GameOwnerStatus.UnknownOwner;
        if (owner.depth != 0 || !owner.ReadyForEvents) return GameOwnerStatus.BusyRetiring;
        owner.depth = 1;
        host = installed;
        return GameOwnerStatus.Ok;
    }

    internal bool TrySealEmptyRoster() =>
        configuredPackageLoad is null && startedEmpty && depth == 0 && installedHost is not null &&
        ReadyForEvents && installedHost.Plugins.TrySealEmptyRoster();

    internal unsafe GameOwnerStatus BindCosts(nuint costToken, delegate* unmanaged[Cdecl]<nuint, byte*, int, byte*, int, ulong, void> sink)
    {
        if (costs is null) return GameOwnerStatus.UnknownOwner;
        if (depth != 0) return GameOwnerStatus.BusyRetiring;
        return costs.Bind(costToken, sink);
    }

    internal PluginImageSource RecaptureConfiguredPackage(string id)
    {
        if (configuredPackageRecapture is null) throw new InvalidOperationException("No configured package origin is available.");
        return configuredPackageRecapture(id);
    }

    internal void LoadConfiguredPackage(string request) =>
        (configuredPackageLoad ?? throw new InvalidOperationException("Hot loading is unavailable for this owner."))(request);

    internal int CompleteStart(Func<string, PluginImageSource>? recaptureConfiguredPackage = null,
        Action<string>? loadConfiguredPackage = null)
    {
        if (!starting || closing || installedHost is null) throw new InvalidOperationException("Host startup was interrupted.");
        if (installedHost.Plugins.HasPendingRetirements)
            throw new InvalidOperationException("An unsuccessful plugin activation still owns resources.");
        using var active = installedHost.Plugins.EnterCallbacks();
        int count = active.Count;
        startedEmpty = count == 0;
        configuredPackageLoad = loadConfiguredPackage;
        configuredPackageRecapture = startedEmpty && loadConfiguredPackage is null ? null : recaptureConfiguredPackage;
        starting = false;
        return count;
    }

    internal void AbortStart()
    {
        configuredPackageRecapture = null;
        configuredPackageLoad = null;
        starting = false;
        closing = true;
    }

    internal void Exit()
    {
        if (depth == 0) throw new InvalidOperationException("Unbalanced event admission.");
        depth--;
    }

    internal static GameOwnerStatus Retire(nint token)
    {
        if (owners is null || !owners.TryGetValue(token, out var owner))
            return GameOwnerStatus.UnknownOwner;
        if (owner.installedHost is not null) return GameOwnerStatus.BusyRetiring;
        owner.closing = true;
        owner.EventInterest?.Detach();
        // Never block the owner thread waiting for the callback which called us.
        if (owner.depth != 0) return GameOwnerStatus.BusyRetiring;
        Remove(token);
        return GameOwnerStatus.Ok;
    }

    internal static GameOwnerStatus StopHost(nint token)
    {
        if (owners is null || !owners.TryGetValue(token, out var owner) || owner.installedHost is not { } host)
            return GameOwnerStatus.UnknownOwner;
        owner.closing = true;
        if (owner.starting || owner.stopping || owner.depth != 0) return GameOwnerStatus.BusyRetiring;
        owner.stopping = true;
        try
        {
            // Once closing, the normal poll cannot acknowledge a failed interest update.
            // Retry it here before releasing any generation still waiting for that acknowledgement.
            host.Commands.Close();
            Exception? interestFailure = null;
            try { owner.EventInterest?.Flush(); }
            catch (Exception failure) { interestFailure = failure; }
            try { host.Plugins.StopAll(); }
            catch (Exception failure) when (interestFailure is not null)
            {
                throw new AggregateException("Event interest and plugin shutdown both failed.", interestFailure, failure);
            }
            if (interestFailure is not null) ExceptionDispatchInfo.Capture(interestFailure).Throw();
            owner.EventInterest?.Detach();
            host.RevokeNativeReads();
            owner.capabilities?.Revoke();
            owner.costs!.Revoke();
            owner.configuredPackageRecapture = null;
            owner.configuredPackageLoad = null;
            Remove(token);
            return GameOwnerStatus.Ok;
        }
        finally { owner.stopping = false; }
    }

    private static void Remove(nint token)
    {
        owners!.Remove(token);
        if (owners.Count == 0) owners = null;
    }
}
