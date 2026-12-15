using System.Numerics;
using SLForge.SDK.Exceptions;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;
using SlForge.Examples.FireLight;

public sealed class FireLightProbe : Plugin
{
    internal const string Queued = "Light probe queued.";
    internal static readonly PointLightSettings Start = new(new(90, 2, 5), new(0.25f, 0.5f, 0.75f, 1f), 32f, 8f);
    internal static readonly Vector4 MovedColor = new(0.5f, 0.25f, 0.125f, 1f);
    FireLightLease? lease;
    ClientPointLight original;
    ClientWorld view;

    public override void OnEnabled()
    {
        Require(ClientWorld.SupportsPrivatePointLights, "optional light capability not installed");
        Commands.Register("fire-light-probe", command =>
        {
            if (command.Args.Count != 1) return "Expected one fixture phase.";
            var phase = command.Args[0];
            return TryPostForSender(command, caller => Act(caller, phase)) ? Queued : "No live sender.";
        });
    }

    void Act(Player player, string phase)
    {
        switch (phase)
        {
            case "start":
                view = player.ClientWorld;
                lease = FireLightLease.TryCreate(player, Start) ?? throw new InvalidOperationException("spawn refused");
                original = lease.Handle;
                Record("created");
                break;
            case "move":
                Require(lease is not null && lease.MoveAndFlicker(new(91, 2, 7), MovedColor, 0), "move refused");
                Record("moved");
                break;
            case "invalid":
                try
                {
                    original.TryUpdate(Start with { Position = new(4, 5, 6), Range = float.NaN });
                    throw new InvalidOperationException("invalid update accepted");
                }
                catch (GameApiArgumentException) { Record("invalid-rejected"); }
                break;
            case "stale-life":
                Require(!original.TryUpdate(Start), "old player life received a light update");
                Record("old-life-rejected");
                break;
            case "stale-connection":
                Require(!original.TryUpdate(Start) && !original.TryDestroy(), "old viewer reused its light");
                lease?.Dispose();
                lease = null;
                Record("old-viewer-rejected");
                break;
            case "stop":
                lease?.Dispose();
                lease?.Dispose();
                Require(!original.TryDestroy(), "duplicate retirement succeeded");
                lease = null;
                Record("destroyed-once");
                break;
            case "queue-before-unload":
                Record("unexpected-queued-work");
                view.TrySpawnPointLight(Start, out _);
                break;
            default:
                throw new InvalidOperationException("Unknown light probe phase");
        }
    }

    public override void OnDisabled()
    {
        // This lifecycle callback still has its original ambient generation tag.
        // Its light scope must already be revoked, for new spawns and old handles.
        Require(!view.TrySpawnPointLight(Start, out _) &&
            !original.TryUpdate(Start) && !original.TryDestroy(), "light scope survived until OnDisabled");
        Record("revoked-before-disabled");
    }

    void Record(string line)
    {
        Directory.CreateDirectory(DataDirectory!);
        File.AppendAllText(Path.Combine(DataDirectory!, "light.txt"), line + "\n");
    }

    static void Require(bool ok, string error)
    {
        if (!ok) throw new InvalidOperationException(error);
    }
}

public sealed class FireLightControl : Plugin
{
    FireLightLease? lease;

    public override void OnEnabled() => Commands.Register("fire-light-control", command =>
    {
        if (command.Args.Count != 1 || command.Args[0] is not ("start" or "move"))
            return "Expected a control operation.";
        var operation = command.Args[0];
        return TryPostForSender(command, caller =>
        {
            if (operation == "start")
                lease = FireLightLease.TryCreate(caller, FireLightProbe.Start with { Position = new(105, 2, 5) })
                    ?? throw new InvalidOperationException("independent light refused");
            else if (lease is null || !lease.MoveAndFlicker(new(105, 2, 7), FireLightProbe.MovedColor, 0))
                throw new InvalidOperationException("independent light no longer available");
        }) ? FireLightProbe.Queued : "No live sender.";
    });

    public override void OnDisabled() => lease?.Dispose();
}
