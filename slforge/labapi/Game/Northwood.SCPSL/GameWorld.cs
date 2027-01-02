extern alias sdk;
using System.Text.Json;
using SdkPlayer = sdk::SLForge.SDK.Features.Players.Player;
using SdkRequests = sdk::SLForge.SDK.World.WorldRequests;

/// <summary>Reads and changes what SLForge has no methods of its own for.</summary>
internal static class GameWorld
{
    /// <summary>Changes with everything that is changed here, so that it is read anew.</summary>
    public static int Version { get; private set; }

    /// <summary>After a change that went another way.</summary>
    public static void Touch() => Version++;

    private static readonly JsonSerializerOptions Format = new() { PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower };

    public static T? Ask<T>(object request, SdkPlayer? player = null) =>
        SdkRequests.TryAsk(JsonSerializer.Serialize(request, Format), out string? answer, player)
            ? JsonSerializer.Deserialize<T>(answer, Format) : default;

    /// <summary>Now, or as soon as the server can be used again.</summary>
    public static void Do(object request, SdkPlayer? player = null) => ServerTurn.Do(() =>
    {
        SdkRequests.TryAsk(JsonSerializer.Serialize(request, Format), out _, player);
        Version++;
    });

    /// <summary>As <see cref="Do"/>, with what the server answers. The default one when it has to wait.</summary>
    public static T? Get<T>(object request, SdkPlayer? player = null)
    {
        T? answer = default;
        ServerTurn.Do(() =>
        {
            answer = Ask<T>(request, player);
            Version++;
        });
        return answer;
    }

    public static float[] Numbers(UnityEngine.Vector3 of) => [of.x, of.y, of.z];
    public static float[] Numbers(UnityEngine.Quaternion of) => [of.x, of.y, of.z, of.w];
    public static UnityEngine.Vector3 Vector(float[]? of) => of is { Length: 3 } ? new(of[0], of[1], of[2]) : default;
    public static UnityEngine.Quaternion Turn(float[]? of) => of is { Length: 4 } ? new(of[0], of[1], of[2], of[3]) : UnityEngine.Quaternion.identity;
}

/// <summary>Something that is read once a frame, and again after a change. What was known last while the server cannot be asked.</summary>
/// <param name="followsChanges">Otherwise only once a frame, for what is big.</param>
internal sealed class Reading<T>(Func<T?> read, bool followsChanges = true) where T : class, new()
{
    private T _known = new();
    private int _frame = -1, _version = -1;

    public T Now
    {
        get
        {
            if (ServerTurn.IsOpen && (_frame != ServerTurn.Frame || (followsChanges && _version != GameWorld.Version)))
            {
                _known = read() ?? _known;
                (_frame, _version) = (ServerTurn.Frame, GameWorld.Version);
            }
            return _known;
        }
    }
}

internal sealed record PlaceState
{
    public float[]? Position { get; init; }
    public float[]? Rotation { get; init; }
    public int? Room { get; init; }
}

internal sealed record RoundDetails
{
    public static readonly Reading<RoundDetails> One = new(() => GameWorld.Ask<RoundDetails>(new { Op = "round" }));
    public bool LobbyLocked { get; init; }
    public bool Locked { get; init; }
    /// <summary><c>RoundStart.Timer</c>. -2 waits for players, as long as the server has not been asked.</summary>
    public short Timer { get; init; } = -2;
    public int ExtraTargets { get; init; }
    public int Targets { get; init; }
    public int ScpKills { get; init; }
    public int EscapedClassDs { get; init; }
    public int EscapedScientists { get; init; }
    public bool FriendlyFire { get; init; }
}

internal sealed record PlayerDetails
{
    public string? DisplayName { get; init; }
    public string? CustomInfo { get; init; }
    public float Ahp { get; init; }
    public float MaxAhp { get; init; }
    public float Hume { get; init; }
    public float MaxHume { get; init; }
    public float[]? Velocity { get; init; }
    public int Unit { get; init; }
    public bool NoclipPermitted { get; init; }
    public bool Intercom { get; init; }
    public bool IsSpeakingOnIntercom { get; init; }
    public ulong Incarnation { get; init; }
}

internal sealed record GeneratorState
{
    public static readonly Reading<List<GeneratorState>> All = new(() => GameWorld.Ask<List<GeneratorState>>(new { Op = "generators" }));
    public uint Id { get; init; }
    public PlaceState? Place { get; init; }
    public bool Unlocked { get; init; }
    public bool Open { get; init; }
    public bool Activating { get; init; }
    public bool Engaged { get; init; }
    public ushort Permissions { get; init; }
    public float ActivationTime { get; init; }
    public float DeactivationTime { get; init; }
    public float Remaining { get; init; }
}

internal sealed record TeslaState
{
    public static readonly Reading<List<TeslaState>> All = new(() => GameWorld.Ask<List<TeslaState>>(new { Op = "teslas" }));
    public uint Id { get; init; }
    public PlaceState? Place { get; init; }
    public float? Inactive { get; init; }
    public bool InProgress { get; init; }
    public float? TriggerRadius { get; init; }
    public float? IdleRadius { get; init; }
}

internal sealed record CameraState
{
    public static readonly Reading<List<CameraState>> All = new(() => GameWorld.Ask<List<CameraState>>(new { Op = "cameras" }));
    public ushort Id { get; init; }
    public int? Room { get; init; }
    public float[]? Position { get; init; }
    public string Label { get; init; } = "";
    public bool IsMain { get; init; }
    public bool IsUsed { get; init; }
}

internal sealed record LockerState
{
    public static readonly Reading<List<LockerState>> All = new(() => GameWorld.Ask<List<LockerState>>(new { Op = "lockers" }));
    public uint Id { get; init; }
    public PlaceState? Place { get; init; }
    /// <summary>The net ids of the pickups in each chamber.</summary>
    public uint[][] Contents { get; init; } = [];
    /// <summary>Whether each chamber has ever been open.</summary>
    public bool[] Opened { get; init; } = [];
}

internal sealed record HazardState
{
    public static readonly Reading<List<HazardState>> All = new(() => GameWorld.Ask<List<HazardState>>(new { Op = "hazards" }));
    public uint Id { get; init; }
    public float[]? Position { get; init; }
    public float Elapsed { get; init; }
    public bool Active { get; init; }
    /// <summary>Connections.</summary>
    public int[] Affected { get; init; } = [];
}

internal sealed record WaveState
{
    /// <summary>In the order of the server: the two big waves, then the small ones.</summary>
    public static readonly Reading<List<WaveState>> All = new(() => GameWorld.Ask<List<WaveState>>(new { Op = "waves" }));
    public float Elapsed { get; init; }
    public float TimeLeft { get; init; }
    public float Interval { get; init; }
    public float PauseLeft { get; init; }
    public int MaxSize { get; init; }
    public float Animation { get; init; }
}

internal sealed record DecontaminationState
{
    public static readonly Reading<DecontaminationState> One =
        new(() => GameWorld.Ask<DecontaminationState>(new { Op = "decontamination" }));
    public int Status { get; init; }
    public float Elapsed { get; init; }
    public float Offset { get; init; }
    public bool IsDecontaminating { get; init; }
}

internal sealed record ToyState
{
    public static readonly Reading<Dictionary<uint, ToyState>> All =
        new(() => GameWorld.Ask<List<ToyState>>(new { Op = "toys" })?.ToDictionary(toy => toy.Id), followsChanges: false);
    public uint Id { get; init; }
    public string Kind { get; init; } = "";
    public uint Parent { get; init; }
    public float[]? Position { get; init; }
    public float[]? Rotation { get; init; }
    public float[]? Scale { get; init; }
    public byte? Smoothing { get; init; }
    public bool? IsStatic { get; init; }
}

internal sealed record ItemState
{
    public int[]? Candies { get; init; }
    public float? Energy { get; init; }
    public bool Broken { get; init; }
    public byte? Phase { get; init; }
    public byte? Mode { get; init; }
    public float? Windup { get; init; }
    public bool? Emitting { get; init; }
    public bool? Tails { get; init; }
    public ushort Permissions { get; init; }
    public bool Worn { get; init; }
}

/// <summary>An SCP, with what belongs to its kind.</summary>
internal sealed record ScpState
{
    public static readonly Reading<List<ScpState>> All = new(() => GameWorld.Ask<List<ScpState>>(new { Op = "states" }), followsChanges: false);
    public uint Id { get; init; }
    public int Scp { get; init; }
    public int Tier { get; init; }
    public float Aux { get; init; }
    public bool MapOpen { get; init; }
    public byte Rage { get; init; }
    public float Vigor { get; init; }
    public bool Submerged { get; init; }
    /// <summary>The net id of whom SCP-049 senses.</summary>
    public uint? Target { get; init; }
    /// <summary>What SCP-049-2 eats.</summary>
    public uint? Ragdoll { get; init; }
}

/// <summary>The rooms a door stands between. They stay the same as long as the map does.</summary>
internal sealed record DoorPlace
{
    private static Dictionary<uint, int[]>? _known;
    public uint Id { get; init; }
    public int[] Rooms { get; init; } = [];

    public static void ForgetAll() => _known = null;

    /// <summary>The rooms on the other side of a room's doors.</summary>
    public static IEnumerable<int> Beside(int room)
    {
        _ = RoomsOf(0);
        return (_known?.Values ?? Enumerable.Empty<int[]>()).Where(rooms => rooms.Contains(room)).SelectMany(rooms => rooms).Where(other => other != room).Distinct();
    }

    public static int[] RoomsOf(uint door)
    {
        // A door that a plugin has made since is not in the list yet.
        if (ServerTurn.IsOpen && _known?.ContainsKey(door) != true && GameWorld.Ask<List<DoorPlace>>(new { Op = "door_rooms" }) is { Count: > 0 } all)
        {
            _known ??= [];
            foreach (DoorPlace place in all)
                _known[place.Id] = place.Rooms;
            _known.TryAdd(door, []);
        }
        return _known?.GetValueOrDefault(door) ?? [];
    }
}
