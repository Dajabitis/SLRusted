using SLForge.SDK.Features.Items;

namespace SLForge.SDK.Events;

/// <summary>
/// A firearm shot was committed (after-only; ammo already spent, hitreg follows).
/// </summary>
public sealed class ShotFiredEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint Serial { get; }
    public ItemTypeId ItemType { get; }
    public ItemTypeId AmmoType { get; }
    public int Bullets { get; }

    internal ShotFiredEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint serial, ItemTypeId itemType, ItemTypeId ammoType, int bullets)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Serial = serial;
        ItemType = itemType;
        AmmoType = ammoType;
        Bullets = bullets;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>A firearm's attachment code changed (after-only; validated code applied).</summary>
public sealed class AttachmentChangedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint Serial { get; }
    public ItemTypeId ItemType { get; }
    public uint OldCode { get; }
    public uint NewCode { get; }

    internal AttachmentChangedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint serial, ItemTypeId itemType, uint oldCode, uint newCode)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Serial = serial;
        ItemType = itemType;
        OldCode = oldCode;
        NewCode = newCode;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>Base identity/item payload shared by the firearm reload lifecycle events.</summary>
public abstract class ReloadEvent
{
    internal ReloadEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint serial, ItemTypeId itemType, bool unloading)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Serial = serial;
        ItemType = itemType;
        Unloading = unloading;
    }

    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint Serial { get; }
    public ItemTypeId ItemType { get; }
    /// <summary>True for an unload, false for a (re)load.</summary>
    public bool Unloading { get; }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>A firearm reload/unload started (after-only).</summary>
public sealed class ReloadStartedEvent : ReloadEvent
{
    internal ReloadStartedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint serial, ItemTypeId itemType, bool unloading)
        : base(connectionId, netId, playerId, incarnation, serial, itemType, unloading) { }
}

/// <summary>A firearm reload/unload completed (after-only).</summary>
public sealed class ReloadCompletedEvent : ReloadEvent
{
    internal ReloadCompletedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint serial, ItemTypeId itemType, bool unloading)
        : base(connectionId, netId, playerId, incarnation, serial, itemType, unloading) { }
}

/// <summary>A firearm reload/unload was cancelled (after-only).</summary>
public sealed class ReloadCancelledEvent : ReloadEvent
{
    internal ReloadCancelledEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint serial, ItemTypeId itemType, bool unloading)
        : base(connectionId, netId, playerId, incarnation, serial, itemType, unloading) { }
}

/// <summary>
/// A firearm was triggered with no live round to fire (after-only; the
/// dry-fire click played, no shot was committed). Shotguns emit one per dry
/// barrel, and a mixed pull may accompany <see cref="ShotFiredEvent"/>.
/// </summary>
public sealed class DryFiredEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint Serial { get; }
    public ItemTypeId ItemType { get; }

    internal DryFiredEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint serial, ItemTypeId itemType)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Serial = serial;
        ItemType = itemType;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}
