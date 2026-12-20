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
}

internal sealed class ManagedEventOwner
{
    [ThreadStatic] private static Dictionary<nint, ManagedEventOwner>? owners;

    private ManagedEventOwner(GameNotifications notifications) => Notifications = notifications;

    internal GameNotifications Notifications { get; }
    private int depth;
    private bool closing;

    // Only the trusted native bootstrap issues IDs, from its never-reused process-wide issuer.
    // The integer is not a GCHandle. A managed lookup never interprets it as an address.
    internal static void Attach(nint token, GameNotifications notifications)
    {
        if (token == 0) throw new ArgumentOutOfRangeException(nameof(token));
        ArgumentNullException.ThrowIfNull(notifications);
        Dictionary<nint, ManagedEventOwner> local = owners ??= new();
        foreach (ManagedEventOwner item in local.Values)
            if (ReferenceEquals(item.Notifications, notifications))
                throw new InvalidOperationException("This event owner is already attached.");
        if (!local.TryAdd(token, new ManagedEventOwner(notifications)))
            throw new InvalidOperationException("The event token is already attached on this thread.");
    }

    internal static GameOwnerStatus Lookup(nint token, out ManagedEventOwner? owner)
    {
        owner = null;
        if (owners is null || !owners.TryGetValue(token, out var item))
            return GameOwnerStatus.UnknownOwner;
        if (item.closing) return GameOwnerStatus.BusyRetiring;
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

    internal void Exit()
    {
        if (depth == 0) throw new InvalidOperationException("Unbalanced event admission.");
        depth--;
    }

    internal static GameOwnerStatus Retire(nint token)
    {
        if (owners is null || !owners.TryGetValue(token, out var owner))
            return GameOwnerStatus.UnknownOwner;
        owner.closing = true;
        // Never block the owner thread waiting for the callback which called us.
        if (owner.depth != 0) return GameOwnerStatus.BusyRetiring;
        owners.Remove(token);
        if (owners.Count == 0) owners = null;
        return GameOwnerStatus.Ok;
    }
}
