using System.Diagnostics.CodeAnalysis;
using SLForge.Host.Game;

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
    private bool starting;
    private bool stopping;

    private ManagedEventOwner(GameNotifications notifications, GameHost? host)
    {
        Notifications = notifications;
        installedHost = host;
        starting = host is not null;
    }

    internal GameNotifications Notifications { get; }
    private int depth;
    private bool closing;

    // Only the trusted native bootstrap issues IDs, from its never-reused process-wide issuer.
    // The integer is not a GCHandle. A managed lookup never interprets it as an address.
    internal static void Attach(nint token, GameNotifications notifications) => Attach(token, notifications, null);

    internal static ManagedEventOwner BeginStart(nint token, GameHost host) => Attach(token, host.Notifications, host);

    private static ManagedEventOwner Attach(nint token, GameNotifications notifications, GameHost? host)
    {
        if (token == 0) throw new ArgumentOutOfRangeException(nameof(token));
        ArgumentNullException.ThrowIfNull(notifications);
        Dictionary<nint, ManagedEventOwner> local = owners ??= new();
        foreach (ManagedEventOwner item in local.Values)
            if (ReferenceEquals(item.Notifications, notifications))
                throw new InvalidOperationException("This event owner is already attached.");
        var owner = new ManagedEventOwner(notifications, host);
        if (!local.TryAdd(token, owner))
            throw new InvalidOperationException("The event token is already attached on this thread.");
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
        if (Lookup(token, out owner) != GameOwnerStatus.Ok || owner is null || owner.depth == int.MaxValue)
            return false;
        owner.depth++;
        return true;
    }

    internal void CompleteStart()
    {
        if (!starting || closing) throw new InvalidOperationException("Host startup was interrupted.");
        starting = false;
    }

    internal void AbortStart()
    {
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
            host.Plugins.StopAll();
            host.RevokeNativeReads();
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
