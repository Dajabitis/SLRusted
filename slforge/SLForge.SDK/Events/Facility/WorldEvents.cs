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
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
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
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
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
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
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
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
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
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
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

/// <summary>A player interacted with an admin toy (after-only).</summary>
public sealed class AdminToyInteractedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint ToyNetId { get; }
    public int ColliderId { get; }
    /// <summary>The toy's interaction permission state for this player.</summary>
    public bool Permitted { get; }
    /// <summary>True when the interaction destroyed the toy.</summary>
    public bool Destroyed { get; }

    internal AdminToyInteractedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint toyNetId, int colliderId, bool permitted, bool destroyed)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        ToyNetId = toyNetId;
        ColliderId = colliderId;
        Permitted = permitted;
        Destroyed = destroyed;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>Landline phone states (`LandlinePhone.PhoneState` wire values).</summary>
public enum LandlinePhoneState
{
    Idle = 0,
    DialingOut = 1,
    Ringing = 2,
    InCall = 3,
    LineBusy = 4,
    Disconnected = 5,
}

/// <summary>A landline phone was used (after-only; state is the phone state after the interaction).</summary>
public sealed class LandlineUsedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint PhoneNetId { get; }
    /// <summary>Phone state after the interaction.</summary>
    public LandlinePhoneState State { get; }

    internal LandlineUsedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint phoneNetId, LandlinePhoneState state)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        PhoneNetId = phoneNetId;
        State = state;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>A human started speaking through the intercom (after-only).</summary>
public sealed class IntercomUsageStartedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }

    internal IntercomUsageStartedEvent(int connectionId, uint netId, int playerId, ulong incarnation)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>Intercom usage ended (after-only; no single subject).</summary>
public sealed class IntercomUsageEndedEvent
{
    internal IntercomUsageEndedEvent()
    {
    }
}

/// <summary>SCP-914 knob settings (wire values).</summary>
public enum Scp914Setting
{
    Rough = 0,
    Coarse = 1,
    OneToOne = 2,
    Fine = 3,
    VeryFine = 4,
}

/// <summary>SCP-914's cycle began (after-only).</summary>
public sealed class Scp914ActivatedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    /// <summary>The knob setting the cycle runs at.</summary>
    public Scp914Setting Setting { get; }

    internal Scp914ActivatedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        Scp914Setting setting)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Setting = setting;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>A generator's door was unlocked (after-only; locked to unlocked transition via the door collider).</summary>
public sealed class GeneratorUnlockedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint GeneratorNetId { get; }

    internal GeneratorUnlockedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint generatorNetId)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        GeneratorNetId = generatorNetId;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>A generator's door toggled open/closed (after-only, via the door collider).</summary>
public sealed class GeneratorDoorToggledEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint GeneratorNetId { get; }
    /// <summary>Door state after the toggle.</summary>
    public bool Opened { get; }

    internal GeneratorDoorToggledEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint generatorNetId, bool opened)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        GeneratorNetId = generatorNetId;
        Opened = opened;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>
/// A started generator activation was stopped before engagement (after-only),
/// either by toggling the switch off or by the cancel button.
/// </summary>
public sealed class GeneratorActivationStoppedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public uint GeneratorNetId { get; }
    /// <summary>True when stopped via the cancel button, false for a switch toggle-off.</summary>
    public bool ViaCancelButton { get; }

    internal GeneratorActivationStoppedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        uint generatorNetId, bool viaCancelButton)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        GeneratorNetId = generatorNetId;
        ViaCancelButton = viaCancelButton;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>SCP-914's knob setting changed (after-only).</summary>
public sealed class Scp914KnobChangedEvent
{
    public int ConnectionId { get; }
    public uint NetId { get; }
    public int PlayerId { get; }
    public ulong PlayerIncarnation { get; }
    public Scp914Setting Previous { get; }
    public Scp914Setting Current { get; }

    internal Scp914KnobChangedEvent(int connectionId, uint netId, int playerId, ulong incarnation,
        Scp914Setting previous, Scp914Setting current)
    {
        ArgumentOutOfRangeException.ThrowIfEqual(connectionId, -1);
        ConnectionId = connectionId;
        NetId = netId;
        PlayerId = playerId;
        PlayerIncarnation = incarnation;
        Previous = previous;
        Current = current;
    }

    public PlayerIncarnationIdentity IncarnationIdentity => new(ConnectionId, NetId, PlayerId, PlayerIncarnation);
    public bool TryGetPlayer(out Player player) => IncarnationIdentity.TryResolve(out player);
    public Player GetPlayer() => IncarnationIdentity.Resolve();
}

/// <summary>
/// An SCP-914 cycle finished processing its contents (after-only).
/// <see cref="ActorIdentity"/> is the activating player when known and
/// resolvable at dispatch; <see cref="Mode"/> is the processing mode wire value.
/// </summary>
public sealed class Scp914CycleCompletedEvent
{
    /// <summary>Activator connection ID, when known. Not durable: prefer <see cref="ActorIdentity"/>.</summary>
    public int? ActorConnectionId { get; }
    /// <summary>Activator incarnation resolved at dispatch, when known.</summary>
    public PlayerIncarnationIdentity? ActorIdentity { get; }
    public Scp914Setting Setting { get; }
    /// <summary>Processing mode bits/value (0 none, 1 Dropped, 2 Inventory, 3 DroppedAndInventory, 4 teleport bit alone, 5 DroppedAndPlayerTeleport, 6 Held, 7 DroppedAndHeld).</summary>
    public int Mode { get; }

    internal Scp914CycleCompletedEvent(PlayerIncarnationIdentity? actorIdentity, Scp914Setting setting, int mode)
    {
        if (!Enum.IsDefined(setting))
            throw new ArgumentOutOfRangeException(nameof(setting));
        if (mode is < 0 or > 7)
            throw new ArgumentOutOfRangeException(nameof(mode));
        ActorIdentity = actorIdentity;
        ActorConnectionId = actorIdentity?.ConnectionId;
        Setting = setting;
        Mode = mode;
    }

    /// <summary>Resolves the activating player; false when none or gone/reused.</summary>
    public bool TryGetActor(out Player actor)
    {
        if (ActorIdentity is { } identity) return identity.TryResolve(out actor);
        actor = default;
        return false;
    }
}
