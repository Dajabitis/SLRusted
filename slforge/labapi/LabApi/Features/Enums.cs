namespace LabApi.Features.Enums;

/// <summary>Where a command was typed.</summary>
public enum CommandType { Console, RemoteAdmin, Client }

[Flags]
public enum PlayerSearchFlags
{
    None = 0, AuthenticatedPlayers = 1, UnauthenticatedPlayers = 2, DummyNpcs = 4, RegularNpcs = 8, Host = 16,
    AuthenticatedAndDummy = AuthenticatedPlayers | DummyNpcs,
}

public enum CameraToyType { None, EzArm, Ez, Hcz, Lcz, Sz }
public enum ShootingTargetToyType { None, Binary, DBoy, Sport }
public enum LockerStructureType { None, Standard, Large, RifleRack, PainkillerCabinet, AdrenalineCabinet }
public enum PedestalLockerType
{
    None, Scp018, Scp207, Scp244, Scp268, Scp500, Scp1344, Scp1576, Scp1853, Scp2176, AntiScp207, Scp1509,
}
public enum GeneratorType { None, EmergencyGenerator, Scp079Generator }
public enum BreakableDoorType { None, Ez, Hcz, Lcz }
public enum TantrumType { None, Tantrum, BrownCandy, SnowTrantrum }
