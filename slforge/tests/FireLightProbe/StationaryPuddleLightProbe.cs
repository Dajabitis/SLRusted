using System.Numerics;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;
using SlForge.Examples.FireLight;

public sealed class StationaryPuddleLightProbe : Plugin
{
    const string Queued = "Puddle light probe queued.";
    static readonly Vector3 Station = new(90f, 1.6f, 5f);
    readonly StationaryPuddleLight lease = new();

    public override void OnEnabled()
    {
        if (!Movement.SupportsEffectiveViewPosition || !ClientWorld.SupportsPrivatePointLights)
            throw new InvalidOperationException("The joint fixture needs both optional capabilities.");
        Commands.Register("stationary-puddle-probe", command =>
        {
            if (command.Args.Count != 1) return "Expected one fixture phase.";
            string phase = command.Args[0];
            return TryPostForSender(command, _ => Act(phase)) ? Queued : "No live sender.";
        });
    }

    void Act(string phase)
    {
        switch (phase)
        {
            case "start":
            case "empty":
                var status = lease.TryStart(phase == "start" ? Station : new(10_000f, 1.6f, 5f));
                Record($"{phase}:{status}:{lease.LogicalRents}:{lease.Copies}");
                break;
            case "sample":
                Record($"sample:{lease.ApplyFlickerSample(0.25f)}:{lease.LogicalRents}:{lease.Copies}");
                break;
            case "stop":
                lease.Dispose();
                lease.Dispose();
                Record($"stop:{lease.LogicalRents}:{lease.Copies}");
                break;
            default:
                throw new InvalidOperationException("Unknown fixture phase.");
        }
    }

    public override void OnDisabled()
    {
        int before = lease.LogicalRents;
        lease.Dispose();
        lease.Dispose();
        Record($"disabled:{before}:{lease.LogicalRents}:{lease.Copies}");
    }

    static void Record(string line)
    {
        // The dynamic load path does not install a scoped managed DataDirectory.
        // This probe is staged only by the runner, under its unique in-memory root.
        var root = global::System.Environment.GetEnvironmentVariable("SLFORGE_PUBLIC_API_FIXTURE")
            ?? throw new InvalidOperationException("Missing stationary light fixture root.");
        var directory = Path.Combine(root, "data", "stationary-puddle-probe");
        Directory.CreateDirectory(directory);
        File.AppendAllText(Path.Combine(directory, "trace.txt"), line + "\n");
    }
}
