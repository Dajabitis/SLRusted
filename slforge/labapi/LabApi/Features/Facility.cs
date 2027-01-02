extern alias sdk;
using System.Diagnostics.CodeAnalysis;
using Interactables.Interobjects;
using Interactables.Interobjects.DoorUtils;
using MapGeneration;
using MapGeneration.Distributors;
using PlayerRoles;
using UnityEngine;
using Random = UnityEngine.Random;
using GeneratorBase = MapGeneration.Distributors.GeneratorBase;
using SdkCassie = sdk::SLForge.SDK.World.Cassie;
using SdkElevator = sdk::SLForge.SDK.World.Elevator;
using SdkGroup = sdk::SLForge.SDK.World.ElevatorGroup;

namespace LabApi.Features.Wrappers;

public static class Map
{
    public static int Seed => SeedSynchronizer.Seed;
    public static IReadOnlyCollection<Room> Rooms => Room.All;
    public static IReadOnlyCollection<LightsController> RoomLights => LightsController.List;
    public static IReadOnlyCollection<Camera> Cameras => Camera.List;
    public static IReadOnlyCollection<Door> Doors => Door.List;
    public static IReadOnlyCollection<Elevator> Elevators => Elevator.List;
    public static IReadOnlyCollection<Tesla> Teslas => Tesla.List;
    public static IReadOnlyCollection<Generator> Generators => Generator.List;
    public static IReadOnlyCollection<Pickup> Pickups => Pickup.List;
    public static IReadOnlyCollection<Ragdoll> Ragdolls => Ragdoll.List;
    public static IReadOnlyCollection<Locker> Lockers => Locker.List;

    private static T? Any<T>(IEnumerable<T> from) where T : class =>
        from.ToArray() is { Length: > 0 } all ? all[Random.Range(0, all.Length)] : null;

    public static Room? GetRandomRoom() => Any(Rooms);
    public static Room? GetRandomRoom(FacilityZone zone) => GetRandomRoom([zone]);
    public static Room? GetRandomRoom(IEnumerable<FacilityZone> zones) => Any(Rooms.Where(room => zones.Contains(room.Zone)));
    public static Door? GetRandomDoor() => Any(Doors);
    public static Door? GetRandomDoor(FacilityZone zone, bool includeBorders) => GetRandomDoor([zone], includeBorders);
    /// <param name="includeBorders">Also those between two zones.</param>
    public static Door? GetRandomDoor(IEnumerable<FacilityZone> zones, bool includeBorders) =>
        Any(Rooms.Where(room => zones.Contains(room.Zone)).SelectMany(room => room.Doors).Distinct()
            .Where(door => includeBorders || door.Rooms.All(room => zones.Contains(room.Zone))));
    public static LightsController? GetRandomLight() => Any(RoomLights);
    public static LightsController? GetRandomLight(FacilityZone zone) => GetRandomLight([zone]);
    public static LightsController? GetRandomLight(IEnumerable<FacilityZone> zones) => Any(RoomLights.Where(light => zones.Contains(light.Room.Zone)));
    public static Camera? GetRandomCamera() => Any(Cameras);
    public static Camera? GetRandomCamera(FacilityZone zone) => GetRandomCamera([zone]);
    public static Camera? GetRandomCamera(IEnumerable<FacilityZone> zones) => Any(Cameras.Where(camera => camera.Room is { } room && zones.Contains(room.Zone)));
    public static Locker? GetRandomLocker() => Any(Lockers);
    public static Locker? GetRandomLocker(FacilityZone zone) => GetRandomLocker([zone]);
    public static Locker? GetRandomLocker(IEnumerable<FacilityZone> zones) => Any(Lockers.Where(locker => locker.Room is { } room && zones.Contains(room.Zone)));
    public static Elevator? GetRandomElevator() => Any(Elevators);
    public static Tesla? GetRandomTesla() => Any(Teslas);
    public static Generator? GetRandomGenerator() => Any(Generators);
    public static Pickup? GetRandomPickup() => Any(Pickups);
    public static Pickup? GetRandomPickup(FacilityZone zone) => GetRandomPickup([zone]);
    public static Pickup? GetRandomPickup(IEnumerable<FacilityZone> zones) => Any(Pickups.Where(pickup => pickup.Room is { } room && zones.Contains(room.Zone)));
    public static Ragdoll? GetRandomRagdoll() => Any(Ragdolls);
    public static Ragdoll? GetRandomRagdoll(FacilityZone zone) => GetRandomRagdoll([zone]);
    public static Ragdoll? GetRandomRagdoll(IEnumerable<FacilityZone> zones) => Any(Ragdolls.Where(body => body.Room is { } room && zones.Contains(room.Zone)));

    private static void Lights(Action<LightsController> change, IEnumerable<FacilityZone>? zones = null)
    {
        foreach (LightsController light in RoomLights)
            if (zones?.Contains(light.Room.Zone) != false)
                change(light);
    }

    public static void TurnOffLights() => Lights(light => light.LightsEnabled = false);
    public static void TurnOffLights(FacilityZone zone) => TurnOffLights([zone]);
    public static void TurnOffLights(IEnumerable<FacilityZone> zones) => Lights(light => light.LightsEnabled = false, zones);
    public static void TurnOffLights(float duration) => Lights(light => light.FlickerLights(duration));
    public static void TurnOffLights(float duration, FacilityZone zone) => TurnOffLights(duration, [zone]);
    public static void TurnOffLights(float duration, IEnumerable<FacilityZone> zones) => Lights(light => light.FlickerLights(duration), zones);
    public static void TurnOnLights() => Lights(light => light.LightsEnabled = true);
    public static void TurnOnLights(FacilityZone zone) => TurnOnLights([zone]);
    public static void TurnOnLights(IEnumerable<FacilityZone> zones) => Lights(light => light.LightsEnabled = true, zones);
    public static void SetColorOfLights(Color color) => Lights(light => light.OverrideLightsColor = color);
    public static void SetColorOfLights(Color color, FacilityZone zone) => SetColorOfLights(color, [zone]);
    public static void SetColorOfLights(Color color, IEnumerable<FacilityZone> zones) => Lights(light => light.OverrideLightsColor = color, zones);
    public static void ResetColorOfLights() => SetColorOfLights(Color.clear);
    public static void ResetColorOfLights(FacilityZone zone) => SetColorOfLights(Color.clear, zone);
    public static void ResetColorOfLights(IEnumerable<FacilityZone> zones) => SetColorOfLights(Color.clear, zones);
}

/// <summary>The lights of a room.</summary>
public class LightsController
{
    private static readonly Dictionary<Room, LightsController> Known = [];
    private bool _isOn = true;
    private Color _color = Color.clear;

    private LightsController(Room room) => Room = room;

    internal static void ForgetAll() => Known.Clear();

    public static IReadOnlyCollection<LightsController> List => [.. Room.All.Select(Get).OfType<LightsController>()];

    public static LightsController? Get(Room? room)
    {
        if (room is null || !room.Sdk.HasLight)
            return null;
        if (!Known.TryGetValue(room, out LightsController? light))
            Known.Add(room, light = new(room));
        return light;
    }

    public Room Room { get; }

    /// <summary>As plugins have set it here; the server does not tell.</summary>
    public bool LightsEnabled
    {
        get => _isOn;
        set
        {
            _isOn = value;
            // Long enough for any round.
            const float ADay = 86400;
            ServerTurn.Do(() => Room.Sdk.TryBlackout(value ? 0 : ADay, out _));
        }
    }

    /// <summary>As plugins have set it here. <see cref="Color.clear"/> gives back the room's own.</summary>
    public Color OverrideLightsColor
    {
        get => _color;
        set
        {
            _color = value;
            ServerTurn.Do(() => Room.Sdk.TrySetLightColor(new(value.r, value.g, value.b, value.a)));
        }
    }

    public void FlickerLights(float duration) => ServerTurn.Do(() => Room.Sdk.TryBlackout(duration, out _));
}

public partial class Room
{
    internal sdk::SLForge.SDK.World.Room Sdk => _room;
    public RoomIdentifier Base { get; }
    internal static IReadOnlyCollection<Room> All => [.. sdk::SLForge.SDK.World.Map.Rooms.Select(Of)];

    public static IEnumerable<Room> Get(RoomName roomName) => All.Where(room => room.Name == roomName);
    public static IEnumerable<Room> Get(FacilityZone facilityZone) => All.Where(room => room.Zone == facilityZone);
    public static IEnumerable<Room> Get(IEnumerable<RoomName> names) => All.Where(room => names.Contains(room.Name));

    /// <summary>Null outside of rooms and while the server cannot be asked.</summary>
    public static Room? GetRoomAtPosition(Vector3 position) =>
        ServerTurn.IsOpen && GameWorld.Ask<int?>(new { Op = "room_at", Position = GameWorld.Numbers(position) }) is { } index ? At(index) : null;
    public static bool TryGetRoomAtPosition(Vector3 position, [NotNullWhen(true)] out Room? room) => (room = GetRoomAtPosition(position)) is not null;

    public LightsController? LightController => LightsController.Get(this);
    public IEnumerable<LightsController> AllLightControllers => LightController is { } light ? [light] : [];
    public IEnumerable<Player> Players => Player.List.Where(player => player.Room == this);
    public IEnumerable<Camera> Cameras => Camera.List.Where(camera => camera.Room == this);
    /// <summary>Those on the other side of its doors.</summary>
    public IEnumerable<Room> ConnectedRooms => DoorPlace.Beside(Index).Select(At).OfType<Room>();
    public bool IsDestroyed => !ServerTurn.IsOpen ? false : !_room.Exists;

    /// <summary>The fewest rooms from one to the other, both with them. Empty when there is no way.</summary>
    public static List<Room> FindPath(Room start, Room end) => FindPath(start, end, _ => 1);

    /// <param name="weightFunction">What it costs to come into a room.</param>
    public static List<Room> FindPath(Room start, Room end, Func<Room, int> weightFunction)
    {
        Dictionary<Room, Room?> cameFrom = new() { [start] = null };
        Dictionary<Room, int> costs = new() { [start] = 0 };
        PriorityQueue<Room, int> next = new();
        next.Enqueue(start, 0);
        while (next.TryDequeue(out Room? room, out _) && room != end)
            foreach (Room other in room.ConnectedRooms)
            {
                int cost = costs[room] + weightFunction(other);
                if (costs.TryGetValue(other, out int known) && known <= cost)
                    continue;
                (costs[other], cameFrom[other]) = (cost, room);
                next.Enqueue(other, cost);
            }
        List<Room> path = [];
        for (Room? at = cameFrom.ContainsKey(end) ? end : null; at is not null; at = cameFrom[at])
            path.Insert(0, at);
        return path;
    }

    public override string ToString() => $"[Room: Name={Name}, Zone={Zone}]";
}

/// <summary>Something that stands in the facility.</summary>
public abstract class Structure
{
    private protected abstract uint Id { get; }
    private protected abstract PlaceState? Place { get; }

    public static IReadOnlyCollection<Structure> List => [.. Generator.List, .. Locker.List];

    public Vector3 Position => GameWorld.Vector(Place?.Position);
    public Quaternion Rotation => GameWorld.Turn(Place?.Rotation);
    public Room? Room => Place?.Room is { } index ? Room.At(index) : null;
    public bool IsDestroyed => Place is null;

    public GameObject GameObject => Part.gameObject;
    public Transform Transform => GameObject.transform;
    private protected abstract Component Part { get; }

    private protected void Put(string name) => Part.Real ??= new FixedPlace(Id, name, Position, Rotation, () => !IsDestroyed);

    public override string ToString() => $"[{GetType().Name}: Position={Position}, Rotation={Rotation}, Room={Room}]";
}

public class Generator : Structure
{
    private static readonly Dictionary<uint, Generator> Known = [];

    private Generator(GeneratorBase generator)
    {
        Base = generator;
        Put("Generator");
    }

    internal static Generator Of(uint id)
    {
        if (!Known.TryGetValue(id, out Generator? known))
            Known.Add(id, known = new(new Scp079Generator(id, new((DoorPermissionFlags)(Find(id)?.Permissions ?? 0)))));
        return known;
    }

    internal static void ForgetAll() => Known.Clear();

    private static GeneratorState? Find(uint id) => GeneratorState.All.Now.Find(state => state.Id == id);
    private GeneratorState State => Find(Id) ?? new();
    private void Set(string field, float value) => GameWorld.Do(new { Op = "set_generator", Id, Field = field, Value = value });

    private protected override uint Id => Base.netId;
    private protected override PlaceState? Place => Find(Id)?.Place;
    private protected override Component Part => Base;

    public static new IReadOnlyCollection<Generator> List => [.. GeneratorState.All.Now.Select(state => Of(state.Id))];
    public static Generator? Get(GeneratorBase? generatorBase) => generatorBase is null ? null : Of(generatorBase.netId);
    public static bool TryGetFromRoom(Room room, [NotNullWhen(true)] out List<Generator>? generators) =>
        (generators = [.. List.Where(generator => generator.Room == room)]) is { Count: > 0 };

    public GeneratorBase Base { get; }
    /// <summary>Seconds from switching it on until it is engaged.</summary>
    public float TotalActivationTime { get => State.ActivationTime; set => Set("activation_time", value); }
    /// <summary>Seconds it takes to lose all progress once it is off.</summary>
    public float TotalDeactivationTime { get => State.DeactivationTime; set => Set("deactivation_time", value); }
    public DoorPermissionFlags RequiredPermissions { get => (DoorPermissionFlags)State.Permissions; set => Set("permissions", (ushort)value); }
    public bool IsOpen { get => State.Open; set => Set("open", value ? 1 : 0); }
    public bool IsUnlocked { get => State.Unlocked; set => Set("unlocked", value ? 1 : 0); }
    public bool Activating { get => State.Activating; set => Set("activating", value ? 1 : 0); }
    public bool Engaged { get => State.Engaged; set => Set("engaged", value ? 1 : 0); }
    public short RemainingTime { get => (short)State.Remaining; set => Set("remaining", value); }
}

public class Tesla
{
    private static readonly Dictionary<uint, Tesla> Known = [];
    private readonly uint _id;

    private Tesla(uint id) => _id = id;

    internal static void ForgetAll() => Known.Clear();

    private static Tesla Of(uint id)
    {
        if (!Known.TryGetValue(id, out Tesla? known))
            Known.Add(id, known = new(id));
        return known;
    }

    /// <summary>The one that stands there, which is all that events tell.</summary>
    internal static Tesla At(Vector3 position) =>
        List.MinBy(tesla => (tesla.Position - position).sqrMagnitude) ?? new Tesla(0) { _known = position };
    private Vector3 _known;

    private TeslaState State => TeslaState.All.Now.Find(state => state.Id == _id) ?? new();

    public static IReadOnlyCollection<Tesla> List => [.. TeslaState.All.Now.Select(state => Of(state.Id))];
    public static bool TryGet(Room room, [NotNullWhen(true)] out Tesla? tesla) => (tesla = List.FirstOrDefault(known => known.Room == room)) is not null;

    public Vector3 Position => State.Place is { } place ? GameWorld.Vector(place.Position) : _known;
    public Quaternion Rotation => GameWorld.Turn(State.Place?.Rotation);
    public Room? Room => State.Place?.Room is { } index ? Room.At(index) : null;
    /// <summary>How many seconds it stays off.</summary>
    public float InactiveTime { get => State.Inactive ?? 0; set => GameWorld.Do(new { Op = "set_tesla", Id = _id, Inactive = value }); }

    public bool IsPlayerInRange(Player player) => IsNear(player, State.TriggerRadius);
    public bool IsPlayerInIdleRange(Player player) => IsNear(player, State.IdleRadius);
    public bool IsAnyPlayerInRange() => Player.List.Any(IsPlayerInRange);
    public bool IsAnyPlayerInIdleRange() => Player.List.Any(IsPlayerInIdleRange);
    private bool IsNear(Player player, float? radius) =>
        player.IsAlive && radius is { } far && (player.Position - Position).sqrMagnitude < far * far;

    /// <summary>At once, without the usual warning: the server has no other way for plugins.</summary>
    public void Trigger() => InstantTrigger();
    public void InstantTrigger() => GameWorld.Do(new { Op = "burst_tesla", Id = _id });
}

/// <summary>One of those SCP-079 looks through.</summary>
public class Camera
{
    private static readonly Dictionary<ushort, Camera> Known = [];
    private readonly ushort _id;
    private readonly CameraState? _seen;

    private Camera(ushort id, CameraState? seen = null) => (_id, _seen) = (id, seen);

    internal static void ForgetAll() => Known.Clear();

    private static Camera Of(ushort id)
    {
        if (!Known.TryGetValue(id, out Camera? known))
            Known.Add(id, known = new(id));
        return known;
    }

    /// <summary>The one that hangs there, which is all that events tell.</summary>
    internal static Camera At(Vector3 position, Room? room)
    {
        const float SamePlace = 0.25f;
        return List.FirstOrDefault(camera => (camera.Position - position).sqrMagnitude < SamePlace)
            ?? new Camera(0, new() { Position = GameWorld.Numbers(position) }) { _room = room };
    }
    private Room? _room;

    private CameraState State => _seen ?? CameraState.All.Now.Find(state => state.Id == _id) ?? new();

    public static IReadOnlyCollection<Camera> List => [.. CameraState.All.Now.Select(state => Of(state.Id))];

    public Vector3 Position => GameWorld.Vector(State.Position);
    public Room? Room => _room ?? (State.Room is { } index ? Room.At(index) : null);
    public bool IsBeingUsed => State.IsUsed;
    /// <summary>The name SCP-079 sees.</summary>
    public string Label => State.Label;
    public override string ToString() => $"[Camera: Position={Position}, Room={Room}]";
}

public partial class Elevator
{
    public static IReadOnlyCollection<Elevator> List =>
        [.. Enum.GetValues<ElevatorGroup>().Where(Exists).Select(group => new Elevator(ElevatorChamber.Of(group)))];
    public static IEnumerable<Elevator> GetByGroup(ElevatorGroup group) => List.Where(elevator => elevator.Group == group);

    private static HashSet<ElevatorGroup> _known = [];
    private static int _readAt = -1;
    private static bool Exists(ElevatorGroup group)
    {
        if (ServerTurn.IsOpen && _readAt != ServerTurn.Frame)
            (_known, _readAt) = ([.. Enum.GetValues<ElevatorGroup>().Where(one => SdkElevator.TryRead((SdkGroup)one, out _))], ServerTurn.Frame);
        return _known.Contains(group);
    }

    public IEnumerable<ElevatorDoor> Doors =>
        Base.Read().Doors is { } ids ? Door.List.OfType<ElevatorDoor>().Where(door => ids.Contains(door.Base.netId)) : [];
    public IEnumerable<Room> Rooms => Doors.SelectMany(door => door.Rooms).Distinct();
    public bool GoingUp => CurrentDestinationLevel > NextDestinationLevel;

    /// <summary>Locks it wherever it is, as the <c>elevator lock</c> command does.</summary>
    public bool DynamicAdminLock
    {
        get => AnyDoorLockedReason.HasFlag(DoorLockReason.AdminCommand);
        set => ServerTurn.Do(() => SdkElevator.TrySetDynamicLock((SdkGroup)Group, value));
    }

    public void LockAllDoors() => DynamicAdminLock = true;
    public void UnlockAllDoors() => DynamicAdminLock = false;
    public static void LockAll() { foreach (Elevator elevator in List) elevator.LockAllDoors(); }
    public static void UnlockAll() { foreach (Elevator elevator in List) elevator.UnlockAllDoors(); }
    public override string ToString() => $"[Elevator: Group={Group}, IsReady={IsReady}, Sequence={CurrentSequence}]";
}

public abstract partial class RespawnWave
{
    private int Number => Base switch
    {
        Respawning.Waves.NtfSpawnWave => 0,
        Respawning.Waves.ChaosSpawnWave => 1,
        Respawning.Waves.NtfMiniWave => 2,
        _ => 3,
    };

    private WaveState Details => WaveState.All.Now.ElementAtOrDefault(Number) ?? new();
    private void Set(string field, double value = 0) => GameWorld.Do(new { Op = "set_wave", Wave = Number, Field = field, Value = value });

    public float TimePassed { get => Details.Elapsed; set => Set("elapsed", value); }
    /// <summary>Seconds.</summary>
    public float PausedTime { get => Details.PauseLeft; set => Set("pause", value); }
    /// <summary>Seconds from the announcement until they are there.</summary>
    public float AnimationTime => Details.Animation;
    public int MaxWaveSize => Details.MaxSize;

    /// <summary>With everything that belongs to it: the helicopter or the car first, then the players.</summary>
    public void InitiateRespawn() => Set("start");
    /// <summary>At once.</summary>
    public void InstantRespawn() => Set("spawn");
    public void PlayRespawnEffect() => Set("animation");
    public void Lock() => IsForcefullyPaused = true;
    public void Unlock() => IsForcefullyPaused = false;
}

/// <summary>That of light containment.</summary>
public static class Decontamination
{
    /// <summary>Seconds since the round began, with what was added to them.</summary>
    public static float ElapsedTime => DecontaminationState.One.Now.Elapsed;
    public static bool IsDecontaminating => DecontaminationState.One.Now.IsDecontaminating;
    public static LightContainmentZoneDecontamination.DecontaminationController.DecontaminationStatus Status
    {
        get => (LightContainmentZoneDecontamination.DecontaminationController.DecontaminationStatus)DecontaminationState.One.Now.Status;
        set => GameWorld.Do(new { Op = "set_decontamination", Field = "status", Value = (int)value });
    }
    /// <summary>Added to the time of the round.</summary>
    public static float Offset
    {
        get => DecontaminationState.One.Now.Offset;
        set => GameWorld.Do(new { Op = "set_decontamination", Field = "offset", Value = value });
    }
}

/// <summary>The voice of the facility.</summary>
public static class Announcer
{
    /// <summary>Also while something still waits for its turn.</summary>
    public static bool IsSpeaking => ServerTurn.IsOpen && SdkCassie.TryGetPendingCount(out int count) && count > 0;

    /// <param name="customSubtitles">The server makes the subtitles from the words and has no others.</param>
    /// <param name="glitchScale">The server has the usual one only.</param>
    public static void Message(string message, string customSubtitles = "", bool playBackground = true, float priority = 0f, float glitchScale = 1f)
    {
        if (!string.IsNullOrWhiteSpace(message))
            ServerTurn.Do(() => SdkCassie.TryEnqueue(message, playBackground, true, priority));
    }

    /// <summary>With noise between the words.</summary>
    /// <param name="glitchChance">From 0 to 1, for each gap.</param>
    /// <param name="jamChance">From 0 to 1, for each gap, that the word before it is said again and again.</param>
    public static void GlitchyMessage(string message, float glitchChance, float jamChance)
    {
        string[] words = message.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        List<string> said = [];
        foreach ((int index, string word) in words.Index())
        {
            if (index > 0)
            {
                if (Random.value < glitchChance)
                    said.Add($".G{Random.Range(1, 7)}");
                if (Random.value < jamChance)
                    said.Add($"JAM_{Random.Range(0, 70):000}_{Random.Range(2, 6)}");
            }
            said.Add(word);
        }
        Message(string.Join(' ', said));
    }

    public static void Clear() => ServerTurn.Do(() => SdkCassie.TryClear());

    public static string ConvertTeam(Team team, string unitName) => team switch
    {
        Team.FoundationForces when unitName.Split('-') is [{ Length: > 0 } unit, var number] =>
            $"CONTAINMENTUNIT NATO_{unit[0]} {number}",
        Team.FoundationForces => "CONTAINMENTUNIT UNKNOWN",
        Team.ChaosInsurgency => "BY CHAOSINSURGENCY",
        Team.Scientists => "BY SCIENCE PERSONNEL",
        Team.ClassD => "BY CLASSD PERSONNEL",
        _ => "UNKNOWN",
    };

    /// <summary>In words that the voice knows.</summary>
    public static string ConvertNumber(int num)
    {
        if (num <= 0)
            return " 0 ";
        List<string> words = [];
        if (num >= 1000)
            words.Add($"{num / 1000} thousand");
        if (num / 100 % 10 > 0)
            words.Add($"{num / 100 % 10} hundred");
        int rest = num % 100;
        if (rest > 20)
            (_, rest) = (Keep($"{rest / 10 * 10}"), rest % 10);
        if (rest > 0)
            words.Add($"{rest}");
        return string.Join(' ', words);

        bool Keep(string word)
        {
            words.Add(word);
            return true;
        }
    }

    /// <summary>"173" and "1 7 3".</summary>
    public static void ConvertScp(RoleTypeId role, out string withoutSpace, out string withSpace) =>
        ConvertScp(role.ToString().Replace("Scp", "SCP-"), out withoutSpace, out withSpace);
    /// <inheritdoc cref="ConvertScp(RoleTypeId, out string, out string)"/>
    public static void ConvertScp(string roleName, out string withoutSpace, out string withSpace)
    {
        string number = roleName.Contains('-') ? roleName.Split('-')[1] : string.Empty;
        (withoutSpace, withSpace) = (number, string.Join(' ', number.ToCharArray()));
    }
}

/// <summary>The older name of <see cref="Announcer"/>.</summary>
public static class Cassie
{
    public static bool IsSpeaking => Announcer.IsSpeaking;
    public static void Message(string message, bool isHeld = false, bool isNoisy = true, bool isSubtitles = true, string customSubtitles = "") =>
        Announcer.Message(message, customSubtitles, isNoisy);
    public static void Message(string message, string customSubtitles = "", bool playBackground = true, float priority = 0f, float glitchScale = 1f) =>
        Announcer.Message(message, customSubtitles, playBackground, priority, glitchScale);
    public static void GlitchyMessage(string message, float glitchChance, float jamChance) => Announcer.GlitchyMessage(message, glitchChance, jamChance);
    public static void Clear() => Announcer.Clear();
    public static string ConvertTeam(Team team, string unitName) => Announcer.ConvertTeam(team, unitName);
    public static string ConvertNumber(int num) => Announcer.ConvertNumber(num);
    public static void ConvertScp(RoleTypeId role, out string withoutSpace, out string withSpace) => Announcer.ConvertScp(role, out withoutSpace, out withSpace);
    public static void ConvertScp(string roleName, out string withoutSpace, out string withSpace) => Announcer.ConvertScp(roleName, out withoutSpace, out withSpace);
}
