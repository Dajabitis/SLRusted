extern alias sdk;
using MapGeneration.Holidays;
using Mirror;
using SdkDecisions = sdk::SLForge.SDK.World.Decisions;

public class RoundSummary : NetworkBehaviour
{
    public enum LeadingTeam : byte { FacilityForces, ChaosInsurgency, Anomalies, Flamingos, Draw }

    internal RoundSummary() { }
}

namespace MapGeneration
{
    public enum FacilityZone { None, LightContainment, HeavyContainment, Entrance, Surface, Other }

    public enum RoomName
    {
        Unnamed, LczClassDSpawn, LczComputerRoom, LczCheckpointA, LczCheckpointB, LczToilets, LczArmory,
        Lcz173, LczGlassroom, Lcz330, Lcz914, LczGreenhouse, LczAirlock, HczCheckpointToEntranceZone,
        HczCheckpointA, HczCheckpointB, HczWarhead, Hcz049, Hcz079, Hcz096, Hcz106, Hcz939, HczMicroHID,
        HczArmory, HczServers, HczTesla, EzCollapsedTunnel, EzGateA, EzGateB, EzRedroom, EzEvacShelter,
        EzIntercom, EzOfficeStoried, EzOfficeLarge, EzOfficeSmall, SzExterior, Pocket, HczTestroom, Hcz127,
        HczAcroamaticAbatement, HczWaysideIncinerator, HczRampTunnel, LczCheckpointC, HczCheckpointC,
        LczGreenhouse2, Hcz953, SzGateA, SzGateB, SzCassie, SzGarage,
    }

    public class SeedSynchronizer : NetworkBehaviour
    {
        internal SeedSynchronizer() { }
        public static bool MapGenerated => SdkDecisions.TryGetMap(out int seed, out _) && seed > 0;
        public static int Seed => SdkDecisions.TryGetMap(out int seed, out _) ? seed : 0;
    }
}

namespace MapGeneration.Holidays
{
    public static class HolidayUtils
    {
        public static HolidayType GetActiveHoliday(bool mustBeForced = false) =>
            SdkDecisions.TryGetMap(out _, out int holiday) ? (HolidayType)holiday : HolidayType.None;
        public static bool IsHolidayActive(HolidayType holiday, bool mustBeForced = false) => GetActiveHoliday() == holiday;
        public static bool IsAnyHolidayActive(bool mustBeForced = false) => GetActiveHoliday() != HolidayType.None;
    }
}

namespace Scp914
{
    public enum Scp914KnobSetting : byte { Rough, Coarse, OneToOne, Fine, VeryFine }
}
