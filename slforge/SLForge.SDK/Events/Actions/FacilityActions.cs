using System.Numerics;

namespace SLForge.SDK.Events;

/// <summary>Someone who uses a door, a locker, a generator that is locked or the button of the Alpha Warhead. The
/// game can be used already before it happens.</summary>
public abstract class AccessEvent : ActionEvent
{
    /// <summary>What is used.</summary>
    public uint ObjectNetId => About.Pending.TargetNetId;
    /// <summary>The game's <c>DoorPermissionFlags</c>.</summary>
    public ushort RequiredPermissions => About.Pending.RequiredPermissions;
    public bool RequiresAllPermissions => About.Pending.RequiresAll;
    /// <summary>Whether it works for the player. True lets them without a keycard, but not through a lock.</summary>
    public bool CanOpen { get => About.Detail != 0; set => Changing.Detail = value ? 1 : 0; }
    public bool IsLocked => About.Pending.IsLocked;
    public bool IsOpen => About.Pending.IsOpen;
}

public sealed class DoorInteractingEvent : AccessEvent
{
    public byte ColliderId => About.Pending.ColliderId;
}

public sealed class LockerInteractingEvent : AccessEvent
{
    public byte Chamber => About.Pending.ColliderId;
    /// <summary>One of the pedestals that hold SCP items.</summary>
    public bool IsScpPedestal => About.Pending.IsScpPedestal;
}

public sealed class GeneratorUnlockingEvent : AccessEvent;

public sealed class WarheadButtonUnlockingEvent : AccessEvent;

/// <summary>The door or the switch of a generator.</summary>
public sealed class GeneratorInteractingEvent : ActionEvent
{
    public uint GeneratorNetId => About.Subject.NetId;
    /// <summary>The switch rather than the door: <c>GeneratorColliderId.Switch</c>.</summary>
    public bool IsSwitch => About.Subject.OldItemType != 0;
    /// <summary>It opens or starts.</summary>
    public bool NewState => About.Subject.IsSet;
}

public sealed class WarheadLeverSwitchingEvent : ActionEvent
{
    public bool IsEnabled { get => About.Detail != 0; set => Changing.Detail = value ? 1 : 0; }
}

/// <summary>The start of the Alpha Warhead. Without a player for the server.</summary>
public sealed class WarheadStartingEvent : ActionEvent
{
    public bool IsAutomatic => About.Subject.IsSet;
}

public sealed class TeslaTriggeringEvent : ActionEvent
{
    public Vector3 Position => About.Subject.Position;
}

public sealed class WaveRespawningEvent : ActionEvent
{
    public WaveKind Wave => (WaveKind)About.Subject.ItemType;
    public int Size => About.Subject.Detail;
}

public sealed class RoundEndingEvent : ActionEvent
{
    public RoundWinner Winner { get => (RoundWinner)About.Winner; set => Changing.Winner = (int)value; }
}

public sealed class AnnouncementPlayingEvent : ActionEvent
{
    public string Text => About.Effect;
}
