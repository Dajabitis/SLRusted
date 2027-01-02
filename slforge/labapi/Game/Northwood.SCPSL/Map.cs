extern alias sdk;
using MapGeneration.Holidays;
using Mirror;
using SdkDecisions = sdk::SLForge.SDK.World.Decisions;

namespace GameCore
{
    /// <summary>The lobby and its countdown.</summary>
    public class RoundStart : NetworkBehaviour
    {
        /// <summary>What the countdown says once the round has started.</summary>
        private const short Started = -1;

        private RoundStart() { }

        public static RoundStart singleton = new();
        public static bool RoundStarted => RoundDetails.One.Now.Timer == Started;
        /// <summary>Seconds, -1 once the round has started and -2 while it waits for players.</summary>
        public short NetworkTimer => RoundDetails.One.Now.Timer;
    }
}

namespace CustomRendering
{
    public enum FogType : byte
    {
        None, Inside, Outside, Decontamination, Hexed, Nuke, Scp244, BecomingFlamingo, HalloweenInside, HalloweenOutside,
        ChristmasInside, ChristmasOutside, PocketDimension,
    }

    /// <summary>The fog that a client draws for itself. Players see nothing of what is set on a server, in the game too; for them there is the effect <c>FogControl</c>.</summary>
    public class FogController : UnityEngine.MonoBehaviour
    {
        private FogController() { }
        public static FogController Singleton { get; } = new();
        public FogType? ForcedFog { get; set; }
    }
}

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

    /// <summary>LabAPI's <c>Room</c> knows more of it.</summary>
    public class RoomIdentifier : UnityEngine.MonoBehaviour
    {
        private readonly int _index;
        private UnityEngine.Bounds? _bounds;

        internal RoomIdentifier(int index, RoomName name, FacilityZone zone) => (_index, Name, Zone) = (index, name, zone);

        public RoomName Name;
        public FacilityZone Zone;

        /// <summary>Empty, at the room, for one that shows nothing and while the server cannot be asked.</summary>
        public UnityEngine.Bounds WorldspaceBounds
        {
            get
            {
                if (_bounds is { } known)
                    return known;
                if (!ServerTurn.IsOpen || GameWorld.Ask<float[][]>(new { Op = "room_bounds", Room = _index }) is not { Length: 2 } ends)
                    return new(transform.position, default);
                UnityEngine.Bounds bounds = default;
                bounds.SetMinMax(GameWorld.Vector(ends[0]), GameWorld.Vector(ends[1]));
                _bounds = bounds;
                return bounds;
            }
        }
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
