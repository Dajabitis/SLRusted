using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using SLForge.Greenfield.Game;
using SLForge.Host.Game;
using SLForge.Host.Loader;
using SLForge.SDK.Plugin;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe class RetiredReloadContracts
{
    private const nint Token = 9411;
    private const string Id = "example.retired-reload";
    private const string ThrowGate = "SLFORGE_CONTRACT_THROW_ON_DISABLE";

    internal static void Run()
    {
        PluginImageSource source = Program.CreateProbeSource(typeof(RetiringProbe));
        var failures = new List<Exception>();
        var host = new GameHost(ManagedNotificationSession.Bind, (_, _, _) => { }, (_, _, error) => failures.Add(error));
        var owner = ManagedEventOwner.BeginStart(Token, host, new NativePluginCost());
        string? saved = Environment.GetEnvironmentVariable(ThrowGate);
        try
        {
            host.Plugins.Load(Id, source);
            owner.CompleteStart(_ => source);
            Require(owner.BindCosts(1, &DiscardCost) == GameOwnerStatus.Ok, "Could not bind owner cost lifetime.");
            long before = Generation(host);
            Environment.SetEnvironmentVariable(ThrowGate, "1");
            PluginLifecycleResult unload = PluginLifecycle.ChangeActivePlugin(Token, Encoding.UTF8.GetBytes(Id), reload: false);
            Require(unload == PluginLifecycleResult.FailedOrIncomplete, "OnDisabled failure must still be reported.");
            Require(GenerationOrNull(host) is null, "The failed retirement left an active generation.");

            // The throw completed retirement: there is no active or pending generation left.
            Environment.SetEnvironmentVariable(ThrowGate, null);
            PluginLifecycleResult reload = PluginLifecycle.ChangeActivePlugin(Token, Encoding.UTF8.GetBytes(Id), reload: true);
            Require(reload == PluginLifecycleResult.Ok, "Reload of a fully retired plugin was not admitted.");
            long after = Generation(host);
            Require(after > before, "Reload did not admit a fresh generation.");

            Require(PluginLifecycle.ChangeActivePlugin(Token, Encoding.UTF8.GetBytes(Id), reload: false) == PluginLifecycleResult.Ok,
                "The reloaded generation could not be unloaded.");
            Require(GenerationOrNull(host) is null, "The clean unload left an active generation.");
            Console.WriteLine($"PASS: retired reload recovered configured package; generation={before}->{after}; expected unload failure logged={failures.Count}");
        }
        finally
        {
            Environment.SetEnvironmentVariable(ThrowGate, saved);
            owner.AbortStart();
            if (ManagedEventOwner.StopHost(Token) != GameOwnerStatus.Ok)
                throw new InvalidOperationException("Managed lifecycle owner did not retire.");
        }
    }

    private static long Generation(GameHost host) =>
        GenerationOrNull(host) ?? throw new InvalidOperationException("Missing active plugin.");

    private static long? GenerationOrNull(GameHost host)
    {
        using var active = host.Plugins.EnterCallbacks();
        for (int i = 0; i < active.Count; i++)
            if (StringComparer.Ordinal.Equals(active[i].Owner.Id, Id)) return active[i].Owner.Number;
        return null;
    }

    private static void Require(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException(message);
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void DiscardCost(nuint token, byte* plugin, int pluginLength, byte* operation, int operationLength, ulong nanos)
    {
    }
}

public sealed class RetiringProbe : Plugin
{
    public override void OnEnabled()
    {
    }

    public override void OnDisabled()
    {
        if (Environment.GetEnvironmentVariable("SLFORGE_CONTRACT_THROW_ON_DISABLE") == "1")
            throw new InvalidOperationException("probe OnDisabled failure");
    }
}
