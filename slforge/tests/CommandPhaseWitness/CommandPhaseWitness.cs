using System;
using System.IO;
using SLForge.SDK.Plugin;

public abstract class CommandPhaseWitness : Plugin
{
    protected abstract string NameTag { get; }

    protected void Record(string line)
    {
        string log = Environment.GetEnvironmentVariable("SLFORGE_COMMAND_PHASE_LOG")
            ?? throw new InvalidOperationException("Missing command fixture evidence path.");
        File.AppendAllText(log, NameTag + ":" + line + "\n");
    }

    protected void Observe(PluginCommandContext context)
    {
        bool scoped = Environment.GetEnvironmentVariable("SLFORGE_COMMAND_PHASE_SCOPED") == "1";
        bool live;
        if (scoped)
        {
            live = context.TryGetScopedSenderIdentity(out var identity);
            if (live && (identity.ConnectionId != context.ConnectionId || !identity.Handle.IsAssigned || identity.NetId == 0))
                throw new InvalidOperationException("Scoped command sender identity mismatched.");
        }
        else
        {
            live = context.TryGetPlayer(out _);
        }
        Record(FormattableString.Invariant(
            $"{context.SenderKind}:{context.ConnectionId}:{context.PlayerIncarnation}:{live}:{context.Name}:{string.Join(",", context.Args)}"));
    }

    public override void OnDisabled() => Record("disabled");
}

public sealed class CommandPhaseFirst : CommandPhaseWitness
{
    protected override string NameTag => "first";
    public override void OnEnabled()
    {
        Commands.RegisterQueuedAdmin("queue-phase-proof", AdminPermission.GivingItems, Observe, "queue-phase-alias");
        Commands.RegisterPublic("tps", _ => { Record("builtin-shadow"); return "witness-builtin-shadow"; });
        Record("enabled");
    }
}

public sealed class CommandPhaseSecond : CommandPhaseWitness
{
    protected override string NameTag => "second";
    public override void OnEnabled()
    {
        Commands.RegisterPublicQueued("queue-phase-proof", Observe, "queue-phase-alias");
        Record("enabled");
    }
}
