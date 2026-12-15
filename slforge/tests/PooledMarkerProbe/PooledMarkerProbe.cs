using System.Numerics;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;
using SlForge.Examples.PooledMarker;

// This fixture runs the exact sample lease logic in the real managed host.
// Only the test can replay a saved callback and inspect the execution receipts.
public sealed class PooledMarkerProbe : Plugin
{
    const string Queued = "Marker probe queued.";
    MarkerSlot slot = null!;
    Action? firstExpiry;
    ulong serial;

    public override void OnEnabled()
    {
        slot = new MarkerSlot(ObserveExpiry);
        Commands.Register("marker-probe", command =>
        {
            if (command.Args.Count != 1) return "Expected one fixture phase.";
            var phase = command.Args[0];
            if (phase is "arm-old" or "arm-now")
            {
                if (command.SenderKind != CommandSenderKind.ServerConsole)
                    return "Only the embedded harness arms the fixture deadline.";
                // This touches only the fixture's private timer, never live Game API.
                // RunOnce(0) posts the callback. The harness chooses drain or unload.
                Require(slot.TryArm(serial, phase == "arm-old" ? TimeSpan.FromMinutes(10) : TimeSpan.Zero));
                return "Expiry armed.";
            }
            if (phase is not ("rent" or "return" or "rent-and-replay"))
                return "Unknown fixture phase.";
            return TryPostForSender(command, caller => Act(caller, phase)) ? Queued : "No live sender.";
        });
    }

    IDisposable ObserveExpiry(TimeSpan delay, Action expire)
    {
        firstExpiry ??= expire;
        var captured = serial;
        return RunOnce(delay, () =>
        {
            expire();
            Record($"expired:{captured}");
        });
    }

    void Act(Player caller, string phase)
    {
        if (phase == "return")
        {
            Require(slot.ReturnFor(caller));
            Require(!slot.ReturnFor(caller)); // Repeat return is idempotent.
            Record($"returned:{serial}");
            return;
        }

        Require(slot.TryRent(caller, ObjectPose.At(new Vector3(80 + 10 * caller.ConnectionId, 2, 5)), out serial));
        Record($"rented:{serial}");
        if (phase == "rent-and-replay")
        {
            if (firstExpiry is not { } replay) throw new InvalidOperationException("No old expiry captured");
            replay(); // This really invokes the old lease callback, independent of timer cancellation.
            Record("old-expiry-invoked");
        }
    }

    void Record(string line)
    {
        Directory.CreateDirectory(DataDirectory!);
        File.AppendAllText(Path.Combine(DataDirectory!, "leases.txt"), line + "\n");
    }

    public override void OnDisabled()
    {
        slot.Retire();
        Record("retired");
    }

    static void Require(bool ok)
    {
        if (!ok) throw new InvalidOperationException("Pooled marker probe refused an expected operation");
    }
}

public sealed class PooledMarkerControl : Plugin
{
    ClientVisual visual;
    static readonly ObjectPose Origin = ObjectPose.At(new Vector3(115, 2, 5));

    public override void OnEnabled() => Commands.Register("marker-control", command =>
    {
        if (command.Args.Count != 1 || command.Args[0] is not ("rent" or "move"))
            return "Expected a control operation.";
        var verb = command.Args[0];
        return TryPostForSender(command, player =>
        {
            var ok = verb == "rent"
                ? player.ClientWorld.TrySpawnPrimitive(PrimitiveShape.Cube, Origin, Vector4.One, out visual)
                : visual.TryUpdate(Origin with { Position = Origin.Position + 2 * Vector3.UnitZ }, Vector4.One);
            if (!ok) throw new InvalidOperationException("Independent owner visual operation failed");
        }) ? "Marker probe queued." : "No live sender.";
    });

    public override void OnDisabled() { }
}
