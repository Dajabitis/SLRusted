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

/// <summary>A generator's activation started via its switch (after-only).</summary>
public sealed class GeneratorStartedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint GeneratorNetId { get; }
    public int ColliderId { get; }

    internal GeneratorStartedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint generatorNetId, int colliderId)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        GeneratorNetId = generatorNetId;
        ColliderId = colliderId;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>
/// A generator reached the engaged state (after-only). <see cref="ActorIdentity"/>
/// is the player who started the activation when one was recorded and still
/// resolvable at dispatch; forced engagements and departed activators have a
/// null actor (the engagement itself is still reported).
/// </summary>
public sealed class GeneratorEngagedEvent
{
    public uint GeneratorNetId { get; }
    /// <summary>Actor connection ID, when an activator was recorded. Not durable: prefer <see cref="ActorIdentity"/>.</summary>
    public int? ActorConnectionId { get; }
    /// <summary>Actor incarnation resolved at dispatch, when an activator was recorded.</summary>
    public PlayerIncarnationIdentity? ActorIdentity { get; }

    internal GeneratorEngagedEvent(uint generatorNetId, PlayerIncarnationIdentity? actorIdentity)
    {
        GeneratorNetId = generatorNetId;
        ActorIdentity = actorIdentity;
        ActorConnectionId = actorIdentity?.ConnectionId;
    }

    /// <summary>Resolves the recorded activator; false when none or gone/reused (out is default).</summary>
    public bool TryGetActor(out Player actor)
    {
        if (ActorIdentity is { } identity) return identity.TryResolve(out actor);
        actor = default;
        return false;
    }
}

/// <summary>
/// A Tesla gate's windup completed against the target captured at trigger
/// time (after-only). The target may have left the lethal radius or died
/// during the windup; lethal damage follows (or not) through the client's
/// hit message (BeforeDamage/PlayerDied).
/// </summary>
public sealed class TeslaShockedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint TeslaGateNetId { get; }

    internal TeslaShockedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint teslaGateNetId)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(connectionId);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        TeslaGateNetId = teslaGateNetId;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}
