extern alias sdk;
using UnityEngine;
using SdkMap = sdk::SLForge.SDK.World.Map;

namespace LabApi.Features.Wrappers;

/// <summary>Something on the floor that one should not step into. Of those that are there, only the puddles are known.</summary>
public class Hazard
{
    private static readonly Dictionary<uint, Hazard> Known = [];
    private protected Hazard(uint id) => Id = id;

    internal static void ForgetAll() => Known.Clear();

    internal uint Id { get; set; }
    private HazardState? Now => HazardState.All.Now.Find(state => state.Id == Id);
    private protected HazardState State => Now ?? new();

    public static IReadOnlyCollection<Hazard> List => [.. HazardState.All.Now.Select(state =>
    {
        if (!Known.TryGetValue(state.Id, out Hazard? known))
            Known.Add(state.Id, known = new TantrumHazard(state.Id));
        return known;
    })];

    public Vector3 SourcePosition => GameWorld.Vector(State.Position);
    public bool IsActive => State.Active;
    public bool IsDestroyed => Now is null;
    public IEnumerable<Player> AffectedPlayers => Player.List.Where(player => State.Affected.Contains(player.Sdk.ConnectionId));
    public Room? Room => Room.GetRoomAtPosition(SourcePosition);
}

public class DecayableHazard : Hazard
{
    private protected DecayableHazard(uint id) : base(id) { }
    /// <summary>Seconds.</summary>
    public float Elapsed => State.Elapsed;
}

/// <summary>The puddle of SCP-173. It always lies flat and has its own size.</summary>
public class TantrumHazard : DecayableHazard
{
    internal TantrumHazard(uint id) : base(id) { }

    public static new IReadOnlyCollection<TantrumHazard> List => [.. Hazard.List.OfType<TantrumHazard>()];

    public static TantrumHazard? Create(Vector3 position, bool networkSpawn = true) => Create(position, default, Vector3.one, networkSpawn);
    public static TantrumHazard? Create(Vector3 position, Quaternion rotation, bool networkSpawn = true) => Create(position, rotation, Vector3.one, networkSpawn);
    public static TantrumHazard? Create(Vector3 position, Quaternion rotation, Vector3 scale, bool networkSpawn = true)
    {
        HashSet<uint> before = [.. List.Select(hazard => hazard.Id)];
        bool isMade = SdkMap.TrySpawnTantrum(new(position.x, position.y, position.z));
        // The server does not say which one it is.
        GameWorld.Touch();
        return isMade ? List.FirstOrDefault(hazard => !before.Contains(hazard.Id)) : null;
    }
}
