namespace SLForge.SDK.Events;

/// <summary>A door interaction actually toggled the door (after-only).</summary>
public sealed class DoorInteractedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint DoorNetId { get; }
    public int ColliderId { get; }
    /// <summary>Target state after the interaction.</summary>
    public bool Opened { get; }

    internal DoorInteractedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint doorNetId, int colliderId, bool opened)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        DoorNetId = doorNetId;
        ColliderId = colliderId;
        Opened = opened;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>An elevator was used successfully (after-only).</summary>
public sealed class ElevatorUsedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint ElevatorNetId { get; }
    public int ColliderId { get; }

    internal ElevatorUsedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint elevatorNetId, int colliderId)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        ElevatorNetId = elevatorNetId;
        ColliderId = colliderId;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>A locker chamber toggled (after-only).</summary>
public sealed class LockerToggledEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint LockerNetId { get; }
    public uint Chamber { get; }
    public int ColliderId { get; }
    public bool Opened { get; }

    internal LockerToggledEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint lockerNetId, uint chamber, int colliderId, bool opened)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        LockerNetId = lockerNetId;
        Chamber = chamber;
        ColliderId = colliderId;
        Opened = opened;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}
