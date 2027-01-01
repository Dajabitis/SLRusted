using System.Diagnostics;
using SLForge.Host.Loader;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

namespace SLForge.Host.Game;

internal enum CommandClaimResult { Unclaimed, Busy, Claimed, Closed }
internal enum CommandExecutionResult { UnknownTicket, Denied, StaleClaim, Handled, Failed, Closed }

/// <summary>Managed half of an owner-thread query/execute transaction. No wire installed.</summary>
internal sealed class GameCommandDispatcher(PluginManager<Plugin> plugins, Action<string, string, long>? recordCost = null)
{
    private sealed record Pending(long Ticket, long Generation, long Registration, PluginCommandContext Invocation,
        string? PluginPermission);
    private Pending? pending;
    private long nextTicket;
    private bool closing;

    /// <summary>Owner teardown irreversibly revokes the outstanding ticket before retiring plugins.</summary>
    internal void Close()
    {
        using var active = plugins.EnterCallbacks();
        closing = true;
        pending = null;
    }

    internal CommandClaimResult Query(string name, IReadOnlyList<string> args, CommandSenderKind sender,
        int? connection, ulong incarnation, ulong effectivePermissions, out long ticket, out string? permission)
    {
        using var active = plugins.EnterCallbacks();
        ticket = 0;
        permission = null;
        if (closing) return CommandClaimResult.Closed;
        if (pending is not null) return CommandClaimResult.Busy;

        long? generation = null;
        long registration = 0;
        string? required = null;
        // ActiveView is lexical ID order. Named chooses first loaded by sequence.
        for (int i = 0; i < active.Count; i++)
        {
            var candidate = active[i];
            if (generation is long earlier && earlier < candidate.Owner.Number) continue;
            if (!candidate.Instance.TryGetCommandClaim(name, sender, out long claim, out string? policy)) continue;
            generation = candidate.Owner.Number;
            registration = claim;
            required = policy;
        }
        if (generation is not long selected) return CommandClaimResult.Unclaimed;

        var invocation = new PluginCommandContext(name, args, sender, connection, incarnation, effectivePermissions);
        ticket = checked(++nextTicket);
        // The server decides about its own permissions. Those of plugins wait for Complete, where the player can be asked about.
        bool isPlugins = required is not null && !AdminPermission.TryParse(required, out _);
        pending = new(ticket, selected, registration, invocation, isPlugins ? required : null);
        permission = isPlugins ? null : required;
        return CommandClaimResult.Claimed;
    }

    /// <summary>The Remote Admin commands of every plugin; the first loaded plugin keeps a shared name.</summary>
    internal List<PluginCommandDescription> DescribeRemoteAdmin(Action<string, Exception> recordFailure)
    {
        using var active = plugins.EnterCallbacks();
        var found = new List<(long Generation, PluginCommandDescription[] Commands)>();
        for (int i = 0; i < active.Count; i++)
        {
            var candidate = active[i];
            // Description and Usage are plugin code.
            try { found.Add((candidate.Owner.Number, candidate.Instance.DescribeRemoteAdminCommands())); }
            catch (Exception error) { recordFailure(candidate.Owner.Id, error); }
        }
        var seen = new HashSet<string>(StringComparer.Ordinal);
        return found.OrderBy(entry => entry.Generation).SelectMany(entry => entry.Commands)
            .Where(command => seen.Add(command.Name))
            .Select(command => command with { Aliases = command.Aliases.Where(seen.Add).ToArray() })
            .ToList();
    }

    /// <summary>The native caller owns the permission verdict. Passing false also closes an abandoned claim.</summary>
    internal CommandExecutionResult Complete(long ticket, bool nativeAuthorized, out string? response)
    {
        using var active = plugins.EnterCallbacks();
        response = null;
        if (closing) return CommandExecutionResult.Closed;
        if (pending is not { } claim || claim.Ticket != ticket) return CommandExecutionResult.UnknownTicket;
        pending = null; // Only the matching ticket is consumed, before handler reentry.
        if (!nativeAuthorized) return CommandExecutionResult.Denied;

        for (int i = 0; i < active.Count; i++)
        {
            var candidate = active[i];
            if (candidate.Owner.Number != claim.Generation) continue;
            object? previous = SlForgeNative.SubscriptionTag;
            long started = Stopwatch.GetTimestamp();
            try
            {
                SlForgeNative.SubscriptionTag = candidate.Owner;
                claim.Invocation.ScopedSenderResolver = candidate.Instance.Context.GameReads.CommandSender;
                if (claim.PluginPermission is { } needed && !claim.Invocation.HasPermission(needed))
                {
                    response = $"You do not have permission to execute this command. ({needed})";
                    return CommandExecutionResult.Failed;
                }
                return candidate.Instance.TryDispatchClaimedCommand(claim.Invocation, claim.Registration, out response)
                    ? claim.Invocation.Failed ? CommandExecutionResult.Failed : CommandExecutionResult.Handled
                    : CommandExecutionResult.StaleClaim;
            }
            finally
            {
                SlForgeNative.SubscriptionTag = previous;
                try { recordCost?.Invoke(candidate.Owner.Id, "command", started); }
                catch (Exception) { /* Timing is best effort. */ }
            }
        }
        return CommandExecutionResult.StaleClaim;
    }
}
