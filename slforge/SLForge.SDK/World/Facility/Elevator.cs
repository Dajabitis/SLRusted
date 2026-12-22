namespace SLForge.SDK.World;

/// <summary>Elevator group ids (`ElevatorGroup` wire values).</summary>
public enum ElevatorGroup
{
    GateA01 = 0,
    GateB = 1,
    LczA01 = 2,
    LczA02 = 3,
    LczB01 = 4,
    LczB02 = 5,
    Nuke01 = 6,
    Scp049 = 7,
    Nuke02 = 8,
    ServerRoom = 9,
    GateA02 = 10,
    Scp914 = 11,
    LczC01 = 12,
    LczC02 = 13,
    SzMiniwaveSpawn01 = 14,
    SzMiniwaveSpawn02 = 15,
    SzMiniwaveSpawn03 = 16,
    SzMiniwaveSpawn04 = 17,
    SzMiniwaveSpawn05 = 18,
    Scp953 = 19,
}

/// <summary>Administrative elevator operations.</summary>
public static class Elevator
{
    /// <summary>Sends a group to a 0-based destination level (admin ElevatorSend semantics, queueing when busy). Administrative sends do not raise ElevatorUsed (that event is for player interactions).</summary>
    public static bool TrySend(ElevatorGroup group, uint level) => SlForgeGame.ElevatorSend((int)group, level);

    /// <summary>Applies or clears the group's dynamic admin lock.</summary>
    public static bool TrySetDynamicLock(ElevatorGroup group, bool locked) => SlForgeGame.ElevatorSetLock((int)group, locked);
}
