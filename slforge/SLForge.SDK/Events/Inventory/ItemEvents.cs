using System.Numerics;
using SLForge.SDK.Features.Items;

namespace SLForge.SDK.Events;

/// <summary>Where a picked-up item came from.</summary>
public enum ItemPickupSource
{
    Search = 0,
    Locker = 1,
    Scp914 = 2,
    EscapeReclaim = 3,
}

/// <summary>Why an item left the inventory as a ground pickup.</summary>
public enum ItemDropReason
{
    Voluntary = 0,
    Thrown = 1,
    Death = 2,
    Disarmed = 3,
    AdminDisarm = 4,
    RoleChange = 5,
    ArmorSwap = 6,
    CapacityOverflow = 7,
    Scp914 = 8,
    Other = 9,
}

/// <summary>Why an item was destroyed without spawning a pickup.</summary>
public enum ItemRemovalCause
{
    Consumed = 0,
    AdminRemove = 1,
    Strip = 2,
    LoadoutReset = 3,
    CustomDestroy = 4,
}

/// <summary>
/// A pickup transfer completed (after-only). <see cref="PickupNetId"/> is 0
/// when the source pickup is unknown (SCP-914 results, candy bags).
/// Items appearing via admin give or role loadout do not raise this event;
/// inventory tracking plugins should resync on role changes.
/// </summary>
public sealed class ItemPickedUpEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint Serial { get; }
    public ItemTypeId ItemType { get; }
    public uint PickupNetId { get; }
    public bool FromLocker { get; }
    public ItemPickupSource Source { get; }

    internal ItemPickedUpEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint serial, ItemTypeId itemType, uint pickupNetId, bool fromLocker, ItemPickupSource source)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Serial = serial;
        ItemType = itemType;
        PickupNetId = pickupNetId;
        FromLocker = fromLocker;
        Source = source;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>
/// An item left the inventory as a ground pickup (after-only).
/// <see cref="PickupNetId"/> is 0 when no pickup spawned (SCP-914 upgrade).
/// </summary>
public sealed class ItemDroppedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint Serial { get; }
    public ItemTypeId ItemType { get; }
    public uint PickupNetId { get; }
    public ItemDropReason Reason { get; }

    internal ItemDroppedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint serial, ItemTypeId itemType, uint pickupNetId, ItemDropReason reason)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Serial = serial;
        ItemType = itemType;
        PickupNetId = pickupNetId;
        Reason = reason;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>The held item changed (after-only). Previous serial/type are 0/-1 for empty hands.</summary>
public sealed class ItemSelectedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint PreviousSerial { get; }
    public ItemTypeId PreviousType { get; }
    public uint Serial { get; }
    public ItemTypeId ItemType { get; }

    internal ItemSelectedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint previousSerial, ItemTypeId previousType, uint serial, ItemTypeId itemType)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        PreviousSerial = previousSerial;
        PreviousType = previousType;
        Serial = serial;
        ItemType = itemType;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>An item was destroyed without spawning a pickup (after-only).</summary>
public sealed class ItemRemovedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint Serial { get; }
    public ItemTypeId ItemType { get; }
    public ItemRemovalCause Cause { get; }

    internal ItemRemovedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint serial, ItemTypeId itemType, ItemRemovalCause cause)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Serial = serial;
        ItemType = itemType;
        Cause = cause;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>Base identity/item payload shared by the item-use lifecycle events.</summary>
public abstract class ItemUseEvent
{
    internal ItemUseEvent(int connectionId, uint netId, int playerId, ulong incarnation,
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

    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint Serial { get; }
    public ItemTypeId ItemType { get; }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>A usable item's use started (after-only).</summary>
public sealed class ItemUseStartedEvent : ItemUseEvent
{
    internal ItemUseStartedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint serial, ItemTypeId itemType) : base(connectionId, netId, playerId, incarnation, serial, itemType) { }
}

/// <summary>A usable item activated (its effect applied; consumption may still follow).</summary>
public sealed class ItemUseActivatedEvent : ItemUseEvent
{
    internal ItemUseActivatedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint serial, ItemTypeId itemType) : base(connectionId, netId, playerId, incarnation, serial, itemType) { }
}

/// <summary>A usable item's use completed (consumed or finished normally).</summary>
public sealed class ItemUseCompletedEvent : ItemUseEvent
{
    /// <summary>Copied before consumption; null for vanilla items. Safe after serial reuse.</summary>
    public string? CustomTypeId { get; }
    public string? CustomState { get; }
    public ulong CustomGeneration { get; }
    public ulong CustomTypeGeneration { get; }

    internal ItemUseCompletedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint serial, ItemTypeId itemType, string? customTypeId = null, string? customState = null,
        ulong customGeneration = 0, ulong customTypeGeneration = 0)
        : base(connectionId, netId, playerId, incarnation, serial, itemType)
    {
        CustomTypeId = customTypeId;
        CustomState = customState;
        CustomGeneration = customGeneration;
        CustomTypeGeneration = customTypeGeneration;
    }
}

/// <summary>A usable item's use was cancelled/interrupted before completion.</summary>
public sealed class ItemUseCancelledEvent : ItemUseEvent
{
    internal ItemUseCancelledEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint serial, ItemTypeId itemType) : base(connectionId, netId, playerId, incarnation, serial, itemType) { }
}

/// <summary>A throwable projectile was spawned from a player's throw (after-only).</summary>
public sealed class ThrowableThrownEvent : ItemUseEvent
{
    /// <summary>The spawned projectile's network id.</summary>
    public uint ProjectileNetId { get; }
    /// <summary>True for a full-strength throw, false for a weak toss or primed drop.</summary>
    public bool Full { get; }
    /// <summary>True only for a cooked snowball throw (primed drops report false, mirroring spawn).</summary>
    public bool Cooked { get; }

    internal ThrowableThrownEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint serial, ItemTypeId itemType, uint projectileNetId,
        bool full, bool cooked)
        : base(connectionId, netId, playerId, incarnation, serial, itemType)
    {
        ProjectileNetId = projectileNetId;
        Full = full;
        Cooked = cooked;
    }
}

/// <summary>Radio range indices (15.0 ships two ranges).</summary>
public enum RadioRange
{
    Short = 0,
    Long = 1,
}

/// <summary>A carried radio's enabled/range state changed (after-only).</summary>
public sealed class RadioToggledEvent : ItemUseEvent
{
    public bool Enabled { get; }
    /// <summary>Radio range after the change.</summary>
    public RadioRange Range { get; }

    internal RadioToggledEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint serial, bool enabled, RadioRange range)
        : base(connectionId, netId, playerId, incarnation, serial, ItemTypeId.Radio)
    {
        Enabled = enabled;
        Range = range;
    }
}

/// <summary>
/// A throwable projectile detonated (after-only). <see cref="AttackerIdentity"/>
/// is the projectile owner when resolvable at dispatch.
/// </summary>
public sealed class GrenadeExplodedEvent
{
    /// <summary>Attacker connection ID, when the owner is known. Not durable: prefer <see cref="AttackerIdentity"/>.</summary>
    public int? AttackerConnectionId { get; }
    /// <summary>Attacker incarnation resolved at dispatch, when known.</summary>
    public PlayerIncarnationIdentity? AttackerIdentity { get; }
    public Vector3 Position { get; }

    internal GrenadeExplodedEvent(PlayerIncarnationIdentity? attackerIdentity, Vector3 position)
    {
        if (!float.IsFinite(position.X) || !float.IsFinite(position.Y) || !float.IsFinite(position.Z))
            throw new ArgumentOutOfRangeException(nameof(position), "Explosion position must be finite");
        AttackerIdentity = attackerIdentity;
        AttackerConnectionId = attackerIdentity?.ConnectionId;
        Position = position;
    }

    /// <summary>Resolves the projectile owner; false when none or gone/reused.</summary>
    public bool TryGetAttacker(out Player attacker)
    {
        if (AttackerIdentity is { } identity) return identity.TryResolve(out attacker);
        attacker = default;
        return false;
    }
}

/// <summary>A Jailbird swing resolved (after-only). Damage is the melee damage dealt by this swing (0 on a miss).</summary>
public sealed class JailbirdAttackedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint Serial { get; }
    public bool Charged { get; }
    public bool HitPlayer { get; }
    public float Damage { get; }

    internal JailbirdAttackedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint serial, bool charged, bool hitPlayer, float damage)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        if (!float.IsFinite(damage) || damage < 0)
            throw new ArgumentOutOfRangeException(nameof(damage), "Jailbird damage must be finite and non-negative");
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Serial = serial;
        Charged = charged;
        HitPlayer = hitPlayer;
        Damage = damage;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>A Jailbird detonated from accumulated wear (after-only).</summary>
public sealed class JailbirdExplodedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint Serial { get; }

    internal JailbirdExplodedEvent(int connectionId, uint netId, int playerId, ulong incarnation, uint serial)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Serial = serial;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>A Micro-HID detonated from overcharge (after-only).</summary>
public sealed class MicroHidExplodedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint Serial { get; }

    internal MicroHidExplodedEvent(int connectionId, uint netId, int playerId, ulong incarnation, uint serial)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Serial = serial;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>A Micro-HID wound down from its cycle (after-only).</summary>
public sealed class MicroHidWindDownEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint Serial { get; }
    /// <summary>Wind-up progress at wind-down (0..1).</summary>
    public float Readiness { get; }

    internal MicroHidWindDownEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint serial, float readiness)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        if (!float.IsFinite(readiness) || readiness < 0 || readiness > 1)
            throw new ArgumentOutOfRangeException(nameof(readiness), "Micro-HID readiness must be within 0..1");
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Serial = serial;
        Readiness = readiness;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}
