using System.Numerics;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;
using static CosmeticFixture;

// In-memory host fixture only. Two private cosmetic markers per migrating owner,
// one private marker and one collider for an independent owner. The Rust harness
// owns the simulated peers and verifies the emitted envelopes, not rendering.
internal static class CosmeticFixture
{
    internal const int A = 1, B = 2, C = 3, ControlLane = 4, SolidLane = 5;
    internal const string Queued = "Cosmetic fixture work queued.";
    internal readonly record struct Marker(PlayerIncarnationIdentity Recipient, ClientVisual Visual);

    internal static void Require(bool ok, string why)
    {
        if (!ok) throw new InvalidOperationException(why);
    }

    internal static Vector3 Origin(int lane) => new(10 * lane, 2, 0);
    internal static ObjectPose Pose(int lane, bool moved = false) =>
        ObjectPose.At(Origin(lane) + (moved ? 7 : 5) * Vector3.UnitZ);

    static Vector4 Color(int lane, bool moved = false) => new(lane / 8f, moved ? 0.85f : 0.25f, 0.3f, 1);

    internal static Marker Spawn(int conn, int lane)
    {
        var player = Players.GetByConnectionId(conn);
        Require(PlayerIncarnationIdentity.TryCapture(player, out var identity) &&
            identity.IsComplete && identity.PlayerId > 0, "Incomplete recipient identity");
        Require(player.ClientWorld.TrySpawnPrimitive(PrimitiveShape.Cube, Pose(lane), Color(lane), out var visual)
            && visual.IsAssigned && visual.NetId != 0, "Private marker did not spawn");
        AssertClear(lane);
        return new(identity, visual);
    }

    internal static void Move(Marker marker, int lane)
    {
        Require(marker.Recipient.TryResolve(out _), "Update requires the captured recipient");
        Require(marker.Visual.TryUpdate(Pose(lane, moved: true), Color(lane, moved: true)),
            "Private marker did not update");
        AssertClear(lane);
    }

    internal static void AssertClear(int lane) =>
        Require(Physics.Raycast(Origin(lane), Vector3.UnitZ, 9f, mask: 1) is null,
            $"Visual-only marker blocked ray in lane {lane}");

    internal static void Record(string directory, string line)
    {
        Directory.CreateDirectory(directory);
        File.AppendAllText(Path.Combine(directory, "cosmetic.log"), line + "\n");
    }
}

public sealed class CosmeticProbe : Plugin
{
    const int MaxMarkers = 2;
    readonly Dictionary<int, Marker> markers = new(MaxMarkers);
    PlayerIncarnationIdentity replacementB;
    uint retiredBVisual;

    public override void OnEnabled()
    {
        Commands.Register("cosmetic-probe", context =>
        {
            if (context.SenderKind != CommandSenderKind.ServerConsole || context.Args.Count != 1)
                return "Cosmetic fixture is console-only.";
            Action? work = context.Args[0] switch
            {
                "start" => Start,
                "move" => MoveInitial,
                "stale-b" => RejectReusedB,
                "swap" => SwapRecipient,
                "move-c" => MoveC,
                "subscribe-b" => SubscribeReplacementB,
                "move-b" => MoveReplacementB,
                "queue-c" => UnexpectedRetiredUpdate,
                _ => null,
            };
            if (work is null) return "Unknown cosmetic fixture phase.";
            RunOnce(TimeSpan.Zero, work);
            return Queued;
        });
    }

    void Add(int connection)
    {
        Require(markers.Count < MaxMarkers && !markers.ContainsKey(connection), "Marker budget exceeded");
        markers.Add(connection, Spawn(connection, connection));
    }

    void Start()
    {
        Require(markers.Count == 0, "Fixture already started");
        Add(A);
        Add(B);
        Record(DataDirectory!, "started");
    }

    void MoveInitial()
    {
        Move(markers[A], A);
        Move(markers[B], B);
        Record(DataDirectory!, "moved");
    }

    // Queue while B is live; deliver after the same connection + player id are reused.
    // These are deliberate negative calls on *only* the old, fixture-owned handle.
    void RejectReusedB()
    {
        var previous = markers[B];
        Require(PlayerIncarnationIdentity.TryCapture(Players.GetByConnectionId(B), out var replacement) &&
            replacement.IsComplete && replacement.ConnectionId == previous.Recipient.ConnectionId &&
            replacement.PlayerId == previous.Recipient.PlayerId && replacement.NetId != previous.Recipient.NetId &&
            replacement.Incarnation != previous.Recipient.Incarnation, "Expected recycled id with a new incarnation");
        Require(!previous.Recipient.TryResolve(out _), "Old recipient resolved after reconnect");
        Require(!previous.Visual.TryUpdate(Pose(B), Vector4.One), "Old visual accepted mutation");
        Require(!previous.Visual.TryDestroy(), "Old visual still existed");
        replacementB = replacement;
        retiredBVisual = previous.Visual.NetId;
        markers.Remove(B);
        Record(DataDirectory!, "stale-b-rejected");
    }

    void SwapRecipient()
    {
        Require(markers.Remove(A, out var previous), "No previous recipient");
        Require(previous.Visual.TryDestroy(), "Old recipient did not lose their marker");
        Add(C);
        Require(markers[C].Visual.NetId != previous.Visual.NetId, "Visual id was reused");
        Record(DataDirectory!, "swapped");
    }

    void MoveC()
    {
        Move(markers[C], C);
        Record(DataDirectory!, "moved-c");
    }

    // Positive control after the packet-silent stale check: the same connection
    // can still receive a newly subscribed marker, but never the retired one.
    void SubscribeReplacementB()
    {
        Require(replacementB.IsComplete && replacementB.TryResolve(out _), "Replacement B not ready");
        Require(markers.Count == 1 && markers.ContainsKey(C), "Subscribe after the A-to-C swap");
        Add(B);
        Require(markers[B].Recipient == replacementB && markers[B].Visual.NetId != retiredBVisual,
            "Expected a new marker for the validated replacement B");
        Record(DataDirectory!, "subscribed-b");
    }

    void MoveReplacementB()
    {
        Move(markers[B], B);
        Record(DataDirectory!, "moved-b");
    }

    void UnexpectedRetiredUpdate()
    {
        // First statement on purpose: even a stale-handle failure must not mask this callback.
        Record(DataDirectory!, "unexpected-retired-update");
        Move(markers[C], C);
    }

    // Do not clean up manually: the host's generation retirement must do it.
    public override void OnDisabled() => Record(DataDirectory!, "retired");
}

public sealed class CosmeticControl : Plugin
{
    Marker? control;
    AdminToy collider;

    public override void OnEnabled()
    {
        Commands.Register("cosmetic-control", context =>
        {
            if (context.SenderKind != CommandSenderKind.ServerConsole || context.Args.Count != 1)
                return "Cosmetic fixture is console-only.";
            Action? work = context.Args[0] switch { "start" => Start, "check" => Check, _ => null };
            if (work is null) return "Unknown cosmetic fixture phase.";
            RunOnce(TimeSpan.Zero, work);
            return Queued;
        });
    }

    void Start()
    {
        Require(control is null && !collider.IsAssigned, "Control already started");
        control = Spawn(C, ControlLane);
        collider = PhysicsBodies.CreateBox(Pose(SolidLane).Position, Quaternion.Identity, Vector3.One,
            PrimitiveFlags.Collidable);
        AssertSolid();
        Record(DataDirectory!, "control-started");
    }

    void Check()
    {
        AssertSolid();
        Move(control ?? throw new InvalidOperationException("No control visual"), ControlLane);
        Record(DataDirectory!, "control-intact");
    }

    void AssertSolid()
    {
        var hit = Physics.Raycast(Origin(SolidLane), Vector3.UnitZ, 9f, mask: 1);
        Require(collider.IsAssigned && collider.Exists && hit?.Group == collider.NetId,
            "Independent owner's control collider missing");
    }

    public override void OnDisabled() { }
}
