using System.Numerics;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

public sealed class PlayerViewProbe : Plugin
{
    Movement retained;
    bool captured;

    public override void OnEnabled()
    {
        Commands.Register("player-view-probe", context =>
        {
            if (context.SenderKind != CommandSenderKind.ServerConsole || context.Args.Count != 2 ||
                !int.TryParse(context.Args[1], out int conn) || conn <= 0 ||
                context.Args[0] is not ("current" or "capture" or "retained"))
            {
                return "Invalid view fixture phase.";
            }

            var mode = context.Args[0];
            RunOnce(TimeSpan.Zero, () => Read(mode, conn));
            return "View fixture queued.";
        });
    }

    void Read(string mode, int conn)
    {
        if (!Movement.SupportsEffectiveViewPosition)
            throw new InvalidOperationException("Optional player view capability was not installed.");
        Movement player;
        if (mode == "retained")
        {
            if (!captured) throw new InvalidOperationException("No captured handle.");
            player = retained;
        }
        else
        {
            player = Players.GetByConnectionId(conn).Movement;
            if (mode == "capture")
            {
                retained = player;
                captured = true;
            }
        }

        bool ok = player.TryGetEffectiveViewPosition(out Vector3 position);
        if (!ok && position != Vector3.Zero)
            throw new InvalidOperationException("Unavailable position returned old coordinates.");
        string result = ok
            ? FormattableString.Invariant($"{position.X:R}\t{position.Y:R}\t{position.Z:R}")
            : "unavailable";
        // Directory load is intentionally used after selection. The legacy load
        // command does not pass scoped storage, so this test writes to its own
        // isolated runner directory rather than falling back to a real plugin path.
        var root = System.Environment.GetEnvironmentVariable("SLFORGE_PUBLIC_API_FIXTURE");
        if (root is null || !Path.IsPathFullyQualified(root) || !Directory.Exists(root))
            throw new InvalidOperationException("Missing isolated view fixture directory.");
        var data = Path.Combine(root, "data", "player-view-probe");
        Directory.CreateDirectory(data);
        File.AppendAllText(Path.Combine(data, "viewpoints.tsv"), result + "\n");
    }

    public override void OnDisabled() { }
}
