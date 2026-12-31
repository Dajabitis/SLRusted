using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using SLForge.Greenfield.Game;
using SLForge.Host.Game;
using SLForge.Host.Loader;
using SLForge.SDK.Plugin;

namespace SLForge.Greenfield.GameContracts;

/// <summary>Besides what a plugin took for each call, the server gets its methods by name.</summary>
internal static unsafe class MethodCostContracts
{
    private static readonly List<(string Plugin, string Operation, ulong Took)> Recorded = [];

    internal static void Run()
    {
        var costs = new NativePluginCost();
        costs.Bind(1, &Record);
        var host = new GameHost(ManagedNotificationSession.Bind, costs.Record, (_, _, failure) => throw failure);
        host.Plugins.Load("methods", Program.CreateProbeSource(typeof(MethodCostProbe)));
        try
        {
            Command(host, "at-once");
            Expect(("methods", "command"), ("SLForge/methods", "MethodCostProbe.AtOnce()"));
            Require(Recorded[0].Took >= Recorded[1].Took && Recorded[1].Took >= 5_000_000, "the method is not part of its call");

            // The call that queues it is the SDK's own.
            Command(host, "queued");
            Expect(("methods", "command"));
            Recorded.Clear();
            Drain(host);
            Expect(("methods", "owner_work"), ("SLForge/methods", "MethodCostProbe.Queued()"));

            // A lambda has the name of the method that it is written in.
            Command(host, "lambda");
            Expect(("methods", "command"), ("SLForge/methods", "MethodCostProbe.OnEnabled()"));

            // What a plugin like the LabAPI bridge says about others is not its own time.
            Command(host, "runs-others");
            Expect(("other", "Theirs()"), ("methods", "command"), ("SLForge/methods", "MethodCostProbe.RunsOthers()"));
            Require(Recorded[2].Took < Recorded[0].Took, "the time of others is in the method that ran them");
        }
        finally
        {
            host.Plugins.StopAll();
            costs.Revoke();
        }
        Require(!PluginCosts.IsMeasured, "still measured after the host has gone");
        Console.WriteLine("PASS: the methods of a plugin are measured where they are called, each nanosecond once");
    }

    private static void Expect(params (string Plugin, string Operation)[] expected)
    {
        var actual = Recorded.Select(row => (row.Plugin, row.Operation)).ToArray();
        Require(actual.SequenceEqual(expected), $"recorded {string.Join(", ", actual)}");
    }

    private static void Command(GameHost host, string name)
    {
        Recorded.Clear();
        Require(host.Commands.Query(name, [], CommandSenderKind.RemoteAdmin, 4, 17, ulong.MaxValue, out long ticket, out _)
            == CommandClaimResult.Claimed, $"{name} was not claimed");
        Require(host.Commands.Complete(ticket, true, out _) == CommandExecutionResult.Handled, $"{name} did not run");
    }

    private static void Drain(GameHost host)
    {
        for (int i = 0; i < 32 && host.OwnerWork.HasPending(); i++) host.OwnerWork.Drain();
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void Record(nuint token, byte* plugin, int pluginLength, byte* operation, int operationLength, ulong took) =>
        Recorded.Add((Encoding.UTF8.GetString(plugin, pluginLength), Encoding.UTF8.GetString(operation, operationLength), took));

    private static void Require(bool good, string message)
    {
        if (!good) throw new InvalidDataException(message);
    }
}

public sealed class MethodCostProbe : Plugin
{
    public override void OnEnabled()
    {
        Commands.Register("at-once", AtOnce);
        Commands.RegisterPublicQueued("queued", Queued);
        Commands.Register("lambda", _ => "ran");
        Commands.Register("runs-others", RunsOthers);
    }

    private static string AtOnce(PluginCommandContext context)
    {
        Thread.Sleep(6);
        return "ran";
    }

    private static void Queued(PluginCommandContext context) { }

    private static string RunsOthers(PluginCommandContext context)
    {
        long started = System.Diagnostics.Stopwatch.GetTimestamp();
        Thread.Sleep(6);
        PluginCosts.Report("other", "Theirs()", System.Diagnostics.Stopwatch.GetTimestamp() - started);
        return "ran";
    }
}
