using SLForge.SDK;
using SLForge.SDK.Plugin;

internal static partial class Program
{
    static void CommandsV2Tests()
    {
        // Permission value type: public canonical names, lookup and unknown rejection.
        Check(AdminPermission.All.Count == 32 &&
            AdminPermission.All.Select(p => p.Name).Distinct(StringComparer.Ordinal).Count() == 32 &&
            AdminPermission.All.All(p => p.Name is not null),
            "all built-in admin permissions are enumerated once");
        Check(AdminPermission.TryParse("broadcasting", out var broadcast) &&
            broadcast == AdminPermission.Broadcasting && broadcast.Name == "Broadcasting" &&
            broadcast.ToString() == "Broadcasting",
            "permission lookup is case-insensitive and returns the canonical value");
        Check(!AdminPermission.TryParse(null, out var missing) && missing == default && missing.Name is null &&
            !AdminPermission.TryParse("", out _) && !AdminPermission.TryParse(" Broadcasting", out _) &&
            !AdminPermission.TryParse("Bogus", out _),
            "undefined and misspelled permissions do not parse");
        Check(AdminPermission.All.Contains(AdminPermission.Vanish) && AdminPermission.Vanish.Name == "Vanish",
            "individual permission properties match the enumeration");

        var plugin = new CountingPlugin();
        Expect<ArgumentException>(() => plugin.Commands.Register("badperm", _ => null, ""));
        Expect<ArgumentException>(() => plugin.Commands.Register("badperm", _ => null, " Broadcasting "));
        Expect<ArgumentException>(() => plugin.Commands.Register("badperm", _ => null, "not a permission"));
        Check(!plugin.TryGetCommandPermission("badperm", out _), "rejected registrations leave no command behind");

        using (plugin.Commands.Register("custom", ["custom-alias"], _ => "not called by query",
            "fixture.CustomPermission"))
        {
            Check(plugin.TryGetCommandPermission("custom", out var custom) &&
                custom == "fixture.CustomPermission" &&
                plugin.TryGetCommandPermission("CUSTOM-ALIAS", out var customAlias) && customAlias == custom,
                "legacy named permissions are sent to the host unchanged, never made public");
        }
        Check(!plugin.TryGetCommandPermission("custom-alias", out _), "custom claim retires with its alias");

        var token = plugin.Commands.Register("canonical", _ => "ok", "broadcasting");
        Check(plugin.TryGetCommandPermission("CANONICAL", out var required) &&
            required == "Broadcasting",
            "string registration canonicalizes a known permission name");
        Check(plugin.TryDispatchCommand(
            new PluginCommandContext("Canonical", [], CommandSenderKind.ServerConsole, null, 0),
            out var canonicalReply) && canonicalReply == "ok",
            "canonicalized command dispatches");
        token.Dispose();
        token.Dispose();
        Check(!plugin.TryGetCommandPermission("canonical", out _), "disposing a registration twice stays disposed");

        // Alias normalization is transactional: failed duplicate registration changes nothing,
        // and an old token cannot unregister a newer registration of the same name.
        Check(!plugin.TryGetCommandPermission("second", out _),
            "one registration owns its primary name and normalized aliases");
        var aliasToken = plugin.Commands.Register("Dup", ["dup", "DUP", "Second"], _ => "dup");
        Check(plugin.CommandNames.SequenceEqual(["dup"]) &&
            plugin.TryGetCommandPermission("primary-not-an-alias", out _) == false &&
            plugin.TryGetCommandPermission("dup", out _) && plugin.TryGetCommandPermission("second", out _),
            "duplicate alias spellings collapse within one registration");
        Check(plugin.TryDispatchCommand(
            new PluginCommandContext("SECOND", [], CommandSenderKind.ServerConsole, null, 0),
            out var aliasReply) && aliasReply == "dup",
            "deduplicated alias still dispatches");
        Expect<InvalidOperationException>(() => plugin.Commands.Register("other", ["SECOND"], _ => "other"));
        Check(!plugin.TryGetCommandPermission("other", out _),
            "failed alias registration does not insert a partial command");
        aliasToken.Dispose();
        var newer = plugin.Commands.Register("dup", _ => "new");
        aliasToken.Dispose();
        Check(plugin.TryDispatchCommand(
            new PluginCommandContext("DUP", [], CommandSenderKind.ServerConsole, null, 0),
            out var newerReply) && newerReply == "new",
            "stale token cannot unregister a later registration of the same name");
        newer.Dispose();

        // Explicit public/queued helpers and immutable argument copies.
        var publicToken = plugin.Commands.RegisterPublic("PubCmd", ctx => string.Join('|', ctx.Args), "pub");
        Check(plugin.TryGetCommandPermission("pubcmd", out var publicPermission) && publicPermission is null &&
            plugin.TryGetCommandPermission("pub", out var aliasPermission) && aliasPermission is null,
            "explicit public registration has no required permission");
        var contextArgs = new[] { "first", "second" };
        var context = new PluginCommandContext("pubcmd", contextArgs, CommandSenderKind.ServerConsole, null, 0);
        contextArgs[0] = "mutated";
        Check(context.Args.Count == 2 && context.Args[0] == "first" && context.Args[1] == "second" &&
            context.Args is not string[],
            "command context snapshots arguments into a read-only copy");
        Check(plugin.TryDispatchCommand(context, out var publicReply) && publicReply == "first|second",
            "explicit public command runs its handler");
        publicToken.Dispose();

        int queuedRuns = 0;
        IReadOnlyList<string>? queuedArgs = null;
        CommandSenderKind queuedKind = default;
        var queuedToken = plugin.Commands.RegisterQueuedAdmin("queued", AdminPermission.GivingItems,
            ctx => { queuedRuns++; queuedArgs = ctx.Args; queuedKind = ctx.SenderKind; }, "q");
        Check(plugin.TryGetCommandPermission("q", out var queuedPermission) &&
            queuedPermission == "GivingItems", "queued admin registration is permission-gated");
        var queuedContext = new PluginCommandContext("Q", contextArgs, CommandSenderKind.RemoteAdmin, 5, 7);
        Check(plugin.TryDispatchCommand(queuedContext, out var queuedReply) && queuedReply == "Queued." &&
            queuedRuns == 0, "queued command admits work without running inline");
        Check(plugin.OwnerWork.DrainOne(out var queuedError) && queuedError is null &&
            queuedRuns == 1 && queuedArgs is not null && queuedArgs.Count == 2 && queuedArgs[0] == "mutated" &&
            queuedKind == CommandSenderKind.RemoteAdmin,
            "queued command executes once in owner work with its context");
        queuedToken.Dispose();
        Check(!plugin.TryDispatchCommand(queuedContext, out _), "disposed queued command is gone");
        Check(plugin.OwnerWork.DrainOne(out _) == false, "disposed queued command adds no owner work");

        var queuedPublic = plugin.Commands.RegisterPublicQueued("pq", ctx => queuedRuns++);
        Check(plugin.TryGetCommandPermission("pq", out var pqPermission) && pqPermission is null &&
            plugin.TryDispatchCommand(new PluginCommandContext("pq", [], CommandSenderKind.ClientConsole, 1, 1),
                out var pqReply) && pqReply == "Queued." && queuedRuns == 1,
            "public queued command queues without a permission");
        Check(plugin.OwnerWork.DrainOne(out var pqError) && pqError is null && queuedRuns == 2,
            "public queued handler runs on the owner queue");
        queuedPublic.Dispose();

        Expect<ArgumentException>(() => plugin.Commands.RegisterQueuedAdmin("badqueued", default, _ => { }));
        Expect<ArgumentNullException>(() => plugin.Commands.RegisterQueued("null-handler", (Action<PluginCommandContext>)null!, permission: null));
        Expect<ArgumentNullException>(() => plugin.Commands.RegisterPublic("null-public", (Func<PluginCommandContext, string?>)null!));

        // A handler may retire its own registration without deadlocking dispatch.
        IDisposable? selfToken = null;
        selfToken = plugin.Commands.Register("selftest", _ => { selfToken!.Dispose(); return "retired"; });
        var selfContext = new PluginCommandContext("selftest", [], CommandSenderKind.ServerConsole, null, 0);
        Check(plugin.TryDispatchCommand(selfContext, out var selfReply) && selfReply == "retired" &&
            !plugin.TryGetCommandPermission("selftest", out _) &&
            !plugin.TryDispatchCommand(selfContext, out _),
            "handler can dispose its own command registration");

        // Registration is transactional: failed policy or alias checks never
        // downgrade an existing admin claim or publish any partial public name.
        Expect<ArgumentException>(() =>
            plugin.Commands.RegisterQueued("badpolicy", ["bad-alias"], _ => queuedRuns++, "Bogus"));
        Check(!plugin.TryGetCommandPermission("badpolicy", out _) &&
            !plugin.TryGetCommandPermission("bad-alias", out _),
            "invalid queued permission claims neither name nor alias");
        using var claimed = plugin.Commands.RegisterQueuedAdmin("claim", AdminPermission.Broadcasting,
            _ => queuedRuns++, "shared");
        Expect<InvalidOperationException>(() =>
            plugin.Commands.RegisterPublicQueued("public-shadow", _ => queuedRuns++, "SHARED"));
        Check(plugin.TryGetCommandPermission("shared", out var stillGated) && stillGated == "Broadcasting" &&
            !plugin.TryGetCommandPermission("public-shadow", out _),
            "a public alias collision preserves the admin claim with no partial registration");

        // A full owner queue refuses queued commands without inline execution.
        // On Stop, the generation discards work that was admitted successfully.
        var full = new CountingPlugin();
        int ranFull = 0;
        full.Commands.RegisterPublicQueued("full", _ => ranFull++);
        var fullContext = new PluginCommandContext("full", [], CommandSenderKind.ServerConsole, null, 0);
        for (int i = 0; i < 64; i++)
            Check(full.TryDispatchCommand(fullContext, out var admission) && admission == "Queued.",
                $"command accepted at queue position {i}");
        Check(full.OwnerWork.HasPending && ranFull == 0 &&
            full.TryDispatchCommand(fullContext, out var overflow) && overflow is not null &&
            overflow.Contains("unavailable") && ranFull == 0,
            "full queue refuses the command without running it inline");
        full.OwnerWork.Stop();
        Check(!full.OwnerWork.HasPending && !full.OwnerWork.DrainOne(out _) && ranFull == 0,
            "generation retirement discards previously admitted commands");

        // A stopped generation cannot queue more work and returns a failure reply.
        var stopped = new CountingPlugin();
        int stoppedRuns = 0;
        stopped.Commands.RegisterQueuedAdmin("stop", AdminPermission.Broadcasting, _ => stoppedRuns++);
        stopped.OwnerWork.Stop();
        Check(stopped.TryDispatchCommand(
                new PluginCommandContext("stop", [], CommandSenderKind.ServerConsole, null, 0),
                out var stoppedReply) && stoppedReply is not null && stoppedReply.Contains("unavailable") &&
            stoppedRuns == 0 && !stopped.OwnerWork.HasPending,
            "queued command reports unavailable work after generation stop");
        stopped.ClearCommandRegistrations();
        Expect<ObjectDisposedException>(() => stopped.Commands.Register("late", _ => null));
        Expect<ObjectDisposedException>(() => stopped.Commands.RegisterQueued("late-q", _ => { }, permission: null));
        Check(!stopped.TryGetCommandPermission("stop", out _), "cleared commands disappear from permission queries");
    }
}
