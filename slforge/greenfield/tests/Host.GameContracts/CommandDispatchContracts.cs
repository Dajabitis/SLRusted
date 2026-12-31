using SLForge.Greenfield.Game;
using SLForge.Host.Game;
using SLForge.Host.Loader;
using SLForge.SDK.Plugin;

namespace SLForge.Greenfield.GameContracts;

internal static class CommandDispatchContracts
{
    internal static void Run()
    {
        var costs = new List<string>();
        var errors = new List<Exception>();
        var host = new GameHost(ManagedNotificationSession.Bind,
            (id, operation, _) => costs.Add($"{id}:{operation}"), (_, _, failure) => errors.Add(failure));
        PluginImageSource source = Program.CreateProbeSource(typeof(CommandSelectionProbe));
        host.Plugins.Load("z-first", source);
        host.Plugins.Load("a-public", source);

        try
        {
            var owner = host.Commands;
            CommandClaimResult Query(string name, out long ticket, out string? permission, string[]? args = null) =>
                owner.Query(name, args ?? [], CommandSenderKind.RemoteAdmin, 4, 17, 0,
                    out ticket, out permission);
            var callerArgs = new[] { "immutable" };
            Require(Query("PROBE-ALIAS", out long deny, out string? policy) == CommandClaimResult.Claimed &&
                policy == "GivingItems", "lexical public plugin beat earlier admin claim");
            Require(Query("probe-alias", out long busy, out _) == CommandClaimResult.Busy && busy == 0,
                "allowed a second unresolved query");
            Require(owner.Complete(deny + 1, true, out _) == CommandExecutionResult.UnknownTicket,
                "foreign ticket consumed live claim");
            Require(owner.Complete(deny, false, out _) == CommandExecutionResult.Denied &&
                !host.OwnerWork.HasPending(), "client deny fell through or enqueued");
            Require(owner.Complete(deny, true, out _) == CommandExecutionResult.UnknownTicket,
                "completed denial was replayable");

            Require(Query("probe-alias", out long accepted, out _, callerArgs) == CommandClaimResult.Claimed,
                "could not re-open claimant transaction");
            callerArgs[0] = "mutated";
            Require(owner.Complete(accepted, true, out string? queued) == CommandExecutionResult.Handled &&
                queued == "Queued." && host.OwnerWork.HasPending(), "did not use SDK deferred registration");
            Require(Observation(host, "z-first") is null, "command body ran inline");
            Require(owner.Complete(accepted, true, out _) == CommandExecutionResult.UnknownTicket,
                "successful approval was replayable");
            Drain(host);
            Require(Observation(host, "z-first") == "probe-alias/4/17/immutable" &&
                Observation(host, "a-public") is null && costs.SequenceEqual(["z-first:command", "z-first:owner_work"]),
                "wrong payload, callback owner, or cost count");

            Require(Query("probe-alias", out long changed, out _) == CommandClaimResult.Claimed,
                "could not pin pre-mutation registration");
            using (var view = host.Plugins.EnterCallbacks())
            {
                var admin = Find(view, "z-first");
                admin.GetType().GetMethod("ReplaceRegistration")!.Invoke(admin, null);
            }
            Require(owner.Complete(changed, true, out _) == CommandExecutionResult.StaleClaim &&
                !host.OwnerWork.HasPending(), "re-registered alias reused stale approval");

            Require(Query("probe-alias", out long stale, out _) == CommandClaimResult.Claimed,
                "could not claim before reload");
            host.Plugins.Reload("z-first", source);
            Require(owner.Complete(stale, true, out _) == CommandExecutionResult.StaleClaim &&
                !host.OwnerWork.HasPending(), "reloaded generation or lower claimant ran stale approval");

            Require(Query("probe-alias", out long fallback, out string? publicPolicy, ["after-reload"]) ==
                CommandClaimResult.Claimed && publicPolicy is null, "fresh lookup did not retain earliest live claim");
            Require(owner.Complete(fallback, true, out _) == CommandExecutionResult.Handled &&
                host.OwnerWork.HasPending(), "public work was not queued");
            host.Plugins.Unload("a-public");
            Drain(host);
            Require(costs.Count(cost => cost.EndsWith(":owner_work")) == 1, "retirement executed queued public work");
            Require(Query("probe-alias", out long latest, out string? again) == CommandClaimResult.Claimed &&
                again == "GivingItems", "fresh admin claimant not restored");
            Require(owner.Complete(latest, false, out _) == CommandExecutionResult.Denied, "abandon did not consume ticket");
            host.Plugins.Unload("z-first");
            Require(Query("probe-alias", out long absent, out _) == CommandClaimResult.Unclaimed &&
                absent == 0 && !host.OwnerWork.HasPending() && errors.Count == 0, "cleanup retained registry or work");
            VerifyPluginPermission(host);
            VerifyOwnerTeardown(source);
            Console.WriteLine("PASS: Greenfield managed command claim order, stale denial, atomic approval and owner teardown (no wire)");
        }
        finally { host.Plugins.StopAll(); }
    }

    /// <summary>The server does not know a plugin's own permission, so the host refuses the command itself.</summary>
    private static void VerifyPluginPermission(GameHost host)
    {
        host.Plugins.Load("own-permission", Program.CreateProbeSource(typeof(OwnPermissionProbe)));
        CommandExecutionResult Run(ulong permissions, out string? response)
        {
            Require(host.Commands.Query("own-permission", [], CommandSenderKind.Query, null, 0, permissions,
                out long ticket, out string? policy) == CommandClaimResult.Claimed && policy is null, "own permission sent to the server");
            return host.Commands.Complete(ticket, true, out response);
        }
        Require(Run(1, out string? refusal) == CommandExecutionResult.Failed && refusal!.Contains("probe.own"),
            "a plugin's own permission was not checked");
        Require(Run(ulong.MaxValue, out string? reply) == CommandExecutionResult.Handled && reply == "ran", "full access was refused");
    }

    private static void VerifyOwnerTeardown(PluginImageSource source)
    {
        var host = new GameHost(ManagedNotificationSession.Bind,
            (_, _, _) => throw new InvalidDataException("A stopped command executed."),
            (_, _, failure) => throw failure);
        const nint token = 8619;
        var installed = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
        try
        {
            host.Plugins.Load("z-first", source);
            installed.CompleteStart();
            var owner = host.Commands;
            Require(owner.Query("probe-alias", ["accepted"], CommandSenderKind.RemoteAdmin, 4, 17, 0,
                out long admitted, out _) == CommandClaimResult.Claimed &&
                owner.Complete(admitted, true, out _) == CommandExecutionResult.Handled &&
                host.OwnerWork.HasPending(), "did not admit pending work before stop");
            Require(owner.Query("probe-alias", ["late"], CommandSenderKind.RemoteAdmin, 4, 17, 0,
                out long delayed, out _) == CommandClaimResult.Claimed, "missing delayed verdict case");

            Require(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok &&
                !host.OwnerWork.HasPending(), "installed stop did not retire pending work");
            Require(owner.Complete(delayed, true, out _) == CommandExecutionResult.Closed,
                "delayed positive authority survived owner teardown");
            Require(owner.Query("probe-alias", [], CommandSenderKind.RemoteAdmin, 4, 17, 0,
                out long newTicket, out _) == CommandClaimResult.Closed && newTicket == 0,
                "stopped owner issued a new ticket");
        }
        finally
        {
            if (ManagedEventOwner.Lookup(token, out _) != GameOwnerStatus.UnknownOwner)
                ManagedEventOwner.StopHost(token);
        }
    }

    private static void Drain(GameHost host)
    {
        for (int i = 0; i < 32 && host.OwnerWork.HasPending(); i++) host.OwnerWork.Drain();
        Require(!host.OwnerWork.HasPending(), "owner queue did not converge");
    }

    private static Plugin Find(PluginManager<Plugin>.ActiveView view, string id)
    {
        for (int i = 0; i < view.Count; i++)
            if (view[i].Owner.Id == id) return view[i].Instance;
        throw new InvalidDataException($"Missing probe '{id}'");
    }

    private static string? Observation(GameHost host, string id)
    {
        using var view = host.Plugins.EnterCallbacks();
        var probe = Find(view, id);
        return (string?)probe.GetType().GetProperty("Observation")!.GetValue(probe);
    }

    private static void Require(bool good, string message)
    {
        if (!good) throw new InvalidDataException(message);
    }
}

public sealed class CommandSelectionProbe : Plugin
{
    private IDisposable? registration;
    public string? Observation { get; private set; }

    public override void OnEnabled() => ReplaceRegistration();

    public void ReplaceRegistration()
    {
        registration?.Dispose();
        registration = Id == "z-first"
            ? Commands.RegisterQueuedAdmin("claim-probe", AdminPermission.GivingItems, Observe, "probe-alias")
            : Commands.RegisterPublicQueued("claim-probe", Observe, "probe-alias");
    }

    private void Observe(PluginCommandContext context)
    {
        Observation = FormattableString.Invariant(
            $"{context.Name}/{context.ConnectionId}/{context.PlayerIncarnation}/{string.Join(",", context.Args)}");
    }
}

public sealed class OwnPermissionProbe : SLForge.SDK.Plugin.Plugin
{
    public override void OnEnabled() => Commands.Register("own-permission", _ => "ran", "probe.own");
}
