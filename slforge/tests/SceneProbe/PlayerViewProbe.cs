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
        Directory.CreateDirectory(DataDirectory!);
        File.AppendAllText(Path.Combine(DataDirectory!, "viewpoints.tsv"), result + "\n");
    }

    public override void OnDisabled() { }
}
