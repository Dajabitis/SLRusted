using System.Numerics;

namespace SLForge.SDK.Events;

public sealed class Scp914KnobChangingEvent : ActionEvent
{
    public Scp914Setting OldSetting => (Scp914Setting)About.Subject.OldItemType;
    public Scp914Setting NewSetting { get => (Scp914Setting)About.Detail; set => Changing.Detail = (int)value; }
}

public sealed class Scp914ActivatingEvent : ActionEvent
{
    public Scp914Setting Setting => (Scp914Setting)About.Subject.Detail;
}

public sealed class Scp049AttackingEvent : ActionEvent
{
    public uint TargetNetId => About.Subject.NetId;
    public bool IsInstantKill => About.Subject.IsSet;
    public bool TryGetTarget(out KnownPlayer target) => TryGetKnown(TargetNetId, out target);
}

/// <summary>SCP-079 in a room.</summary>
public sealed class Scp079RoomEvent : ActionEvent
{
    /// <summary>The number of the room, -1 for none.</summary>
    public int Room => About.Hit.VictimRoom;
    public Vector3 Position => About.Position;
}

public sealed class Scp079ZoneBlackoutEvent : ActionEvent
{
    public FacilityZone Zone => (FacilityZone)About.Subject.Detail;
}

/// <summary>A player who becomes a target of SCP-096.</summary>
public sealed class Scp096TargetAddingEvent : ActionEvent
{
    public uint TargetNetId => About.Subject.NetId;
    /// <summary>They looked at its face, rather than hurt it.</summary>
    public bool HasLooked => About.Subject.IsSet;
    public bool TryGetTarget(out KnownPlayer target) => TryGetKnown(TargetNetId, out target);
}

public sealed class Scp3114DancingEvent : ActionEvent
{
    public int Dance => About.Subject.Detail;
}
