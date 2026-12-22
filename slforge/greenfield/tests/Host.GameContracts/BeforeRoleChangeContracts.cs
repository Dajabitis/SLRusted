using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.SDK.Events;
using SLForge.SDK.Exceptions;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Plugin;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe class BeforeRoleChangeContracts
{
    private const string Gate = "SLFORGE_PRIVATE_BEFORE_ROLE_CHANGE";
    private const string LowerGate = "SLFORGE_PRIVATE_LOCAL_OBSERVATIONS_POST";
    private const int Ok = (int)DecisionStatus.Ok;
    private const int Invalid = (int)DecisionStatus.InvalidInput;
    private const int Error = (int)DecisionStatus.HostError;
    private const string Reason = "role-\u00e9\0reason";

    internal static void Run()
    {
        string? saved = Environment.GetEnvironmentVariable(Gate);
        string? savedLower = Environment.GetEnvironmentVariable(LowerGate);
        try
        {
            Environment.SetEnvironmentVariable(LowerGate, "1");
            Check(sizeof(BeforeRoleChangeProposal) == 12 &&
                  Marshal.OffsetOf<BeforeRoleChangeProposal>(nameof(BeforeRoleChangeProposal.SpawnFlags)).ToInt64() == 4 &&
                  Marshal.OffsetOf<BeforeRoleChangeProposal>(nameof(BeforeRoleChangeProposal.Cancelled)).ToInt64() == 8,
                "Decision proposal shape drift");
            CheckOwner(enabled: false, token: 9041);
            CheckOwner(enabled: true, token: 9043);
            CheckReplacement(retired: 9043, current: 9045);
        }
        finally
        {
            Environment.SetEnvironmentVariable(Gate, saved);
            Environment.SetEnvironmentVariable(LowerGate, savedLower);
        }
        Console.WriteLine("PASS: direct role decision; immutable capture, staged rollback, sticky veto and owner/refusal gates");
    }

    private static void CheckOwner(bool enabled, nint token)
    {
        Environment.SetEnvironmentVariable(Gate, enabled ? "1" : null);
        uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
        var calls = new List<string>();
        var failures = new List<Exception>();
        var host = GameHost.WithNativeReads(token + 1, services, 8,
            (plugin, operation, _) => calls.Add($"{plugin}/{operation}"),
            (_, _, failure) => failures.Add(failure));
        var owner = ManagedEventOwner.BeginStart(token, host, new NativePluginCost());
        bool attached = true;
        try
        {
            host.Plugins.Load("z-observer", Program.CreateProbeSource(typeof(BeforeRoleChangeObserver)));
            host.Plugins.Load("a-mutator", Program.CreateProbeSource(typeof(BeforeRoleChangeMutator)));
            PlayerIdentityV1 actor = new() { ConnectionId = 17, NetId = 23, PlayerId = -4, Incarnation = 207 };
            var seed = new BeforeRoleChangeProposal { NewRole = 6, SpawnFlags = 0x81, Cancelled = 0 };
            ExpectUnchanged(Error, token, actor, 2, null, 0, seed, "starting");
            owner.CompleteStart();
            ExpectUnchanged(Error, token, actor, 2, null, 0, seed, "costs unbound");
            Check(owner.BindCosts(1, &Cost) == GameOwnerStatus.Ok, "Cost bind was not acknowledged");

            // The one-time construction flag is immutable for this owner.
            Environment.SetEnvironmentVariable(Gate, enabled ? null : "1");
            CheckOffers(enabled, token);
            if (!enabled)
            {
                ExpectUnchanged(Error, token, actor, 2, null, 0, seed, "disabled");
                Check(calls.Count == 0 && failures.Count == 0, "Disabled observer was entered");
                return;
            }

            var badActor = actor;
            badActor.ConnectionId = -1;
            ExpectUnchanged(Invalid, token, badActor, 2, null, 0, seed, "negative connection");
            badActor = actor;
            badActor.Reserved = 1;
            ExpectUnchanged(Invalid, token, badActor, 2, null, 0, seed, "dirty reserved");
            ExpectUnchanged(Invalid, token, actor, -129, null, 0, seed, "previous role out of range");
            var badSeed = seed;
            badSeed.NewRole = 128;
            ExpectUnchanged(Invalid, token, actor, 2, null, 0, badSeed, "requested role out of range");
            badSeed = seed;
            badSeed.SpawnFlags = 256;
            ExpectUnchanged(Invalid, token, actor, 2, null, 0, badSeed, "flags out of range");
            badSeed = seed;
            badSeed.Cancelled = 2;
            ExpectUnchanged(Invalid, token, actor, 2, null, 0, badSeed, "cancel out of range");
            byte malformed = 0xff;
            ExpectUnchanged(Invalid, token, actor, 2, &malformed, 1, seed, "invalid UTF-8");
            byte* overlong = stackalloc byte[4097];
            ExpectUnchanged(Invalid, token, actor, 2, overlong, 4097, seed, "reason too long");
            ExpectUnchanged(Invalid, token, actor, 2, &malformed, -1, seed, "negative reason length");
            ExpectUnchanged(Invalid, token, actor, 2, null, 1, seed, "missing reason");
            Check(Invoke(token, null, 2, null, 0, &seed) == Invalid &&
                Invoke(token, &actor, 2, null, 0, null) == Invalid, "Null actor or proposal accepted");
            Check(ManagedEventOwner.TryEnter(token, out var entered), "Could not hold owner callback");
            try { ExpectUnchanged(Error, token, actor, 2, null, 0, seed, "nested owner entry"); }
            finally { entered!.Exit(); }
            ExpectUnchanged(Error, 0, actor, 2, null, 0, seed, "zero token");
            var foreignActor = actor;
            var foreignSeed = seed;
            int ownerThread = Environment.CurrentManagedThreadId;
            Task.Run(() =>
            {
                Check(Environment.CurrentManagedThreadId != ownerThread, "Foreign test reused the owner thread");
                ExpectUnchanged(Error, token, foreignActor, 2, null, 0, foreignSeed, "foreign owner thread");
            }).WaitAsync(TimeSpan.FromSeconds(5)).GetAwaiter().GetResult();
            Check(calls.Count == 0 && failures.Count == 0, "Refusal entered a plugin");

            byte[] reason = Encoding.UTF8.GetBytes(Reason);
            var result = seed;
            var normalActor = actor;
            fixed (byte* bytes = reason)
                Check(Invoke(token, &normalActor, 2, bytes, reason.Length, &result) == Ok,
                    "Well-formed Unicode reason was refused");
            Array.Clear(reason); // A retained managed event cannot alias the borrowed bytes.
            Check(result.NewRole == (int)RoleTypeId.ClassD && result.SpawnFlags == 255 && result.Cancelled == 0,
                "New role/All conversion or per-handler rollback violated");
            Check(EqualActor(normalActor, actor), "Read-only actor changed");
            var normal = RetainedObserverEvent(host);
            Check(normal.PreviousRole == RoleTypeId.Spectator && normal.ChangeReason == Reason &&
                normal.ConnectionId == 17 && normal.NetId == 23 && normal.PlayerId == -4 &&
                normal.PlayerIncarnation == 207 && normal.SpawnFlags == RoleSpawnFlags.All && !normal.IsCancelled,
                "Typed SDK snapshot or neighboring observer disagrees");

            // Empty Reason permits null; unnamed signed role and unnamed byte bits remain representable.
            actor = new PlayerIdentityV1 { ConnectionId = 5 };
            result = new BeforeRoleChangeProposal { NewRole = -128, SpawnFlags = 0x81, Cancelled = 1 };
            Check(Invoke(token, &actor, 127, null, 0, &result) == Ok &&
                result.NewRole == -128 && result.SpawnFlags == 0x81 && result.Cancelled == 1,
                "Sparse actor, empty reason, unknown role/bits or prior veto rejected/changed");
            var sparse = RetainedObserverEvent(host);
            Check(sparse.ChangeReason == string.Empty && (int)sparse.PreviousRole == 127 &&
                  sparse.PlayerIncarnation == 0 && sparse.NetId == 0 && sparse.PlayerId == 0,
                "Sparse snapshot was fabricated");

            byte[] veto = "veto"u8.ToArray();
            result = seed;
            fixed (byte* bytes = veto)
                Check(Invoke(token, &actor, 2, bytes, veto.Length, &result) == Ok, "Valid veto was refused");
            Check(result.Cancelled == 1 && result.NewRole == 6 && result.SpawnFlags == 0x81 &&
                RetainedObserverEvent(host).IsCancelled, "A later throwing handler erased a valid veto or partially applied");
            string[] pair = ["a-mutator/before_role_change", "z-observer/before_role_change"];
            Check(calls.SequenceEqual(pair.Concat(pair).Concat(pair)) && failures.Count == 0,
                "A malformed arm entered the callbacks or plugin delivery order/cost changed");

            Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok, "Owner failed to stop");
            attached = false;
            ExpectUnchanged(Error, token, actor, 2, null, 0, seed, "retired token");
            Check(calls.Count == 6, "Stale owner reached a callback");
        }
        finally
        {
            if (attached) Check(ManagedEventOwner.StopHost(token) == GameOwnerStatus.Ok, "Owner cleanup failed");
        }
    }

    private static void CheckOffers(bool enabled, nint token)
    {
        delegate* unmanaged[Cdecl]<nint, void*, nuint, int> get = &GameIngress.GetGameEvents;
        foreach (nuint capacity in new nuint[] { 576, 583, 584 })
        {
            Events output = default;
            bool roleOffered = enabled && capacity == 584;
            Check(get(token, &output, capacity) == 0 &&
                  output.Bytes == (roleOffered ? 584u : 576u) &&
                  output.LandlineUsed != null && output.SpectatingTargetChanged != null &&
                  (output.BeforeRoleChange != null) == roleOffered,
                $"Cold role offer misreported capacity {capacity}");
        }
    }

    private static void CheckReplacement(nint retired, nint current)
    {
        Environment.SetEnvironmentVariable(Gate, "1");
        uint* services = stackalloc uint[2] { 8, Services.ContractMajor };
        int calls = 0;
        var host = GameHost.WithNativeReads(current + 1, services, 8,
            (_, _, _) => calls++, static (_, _, _) => { });
        var owner = ManagedEventOwner.BeginStart(current, host, new NativePluginCost());
        try
        {
            host.Plugins.Load("replacement", Program.CreateProbeSource(typeof(BeforeRoleChangeObserver)));
            owner.CompleteStart();
            Check(owner.BindCosts(1, &Cost) == GameOwnerStatus.Ok, "Replacement costs unbound");
            var identity = new PlayerIdentityV1 { ConnectionId = 18, NetId = 29, Incarnation = 313 };
            var seed = new BeforeRoleChangeProposal { NewRole = 6, SpawnFlags = 0x81, Cancelled = 1 };
            ExpectUnchanged(Error, retired, identity, 2, null, 0, seed, "retired token with replacement live");
            Check(calls == 0 && Invoke(current, &identity, 2, null, 0, &seed) == Ok && calls == 1 &&
                  seed.NewRole == 6 && seed.SpawnFlags == 0x81 && seed.Cancelled == 1,
                "Same-thread fresh owner did not handle exactly one generation");
        }
        finally { Check(ManagedEventOwner.StopHost(current) == GameOwnerStatus.Ok, "Replacement cleanup failed"); }
    }

    private static int Invoke(nint token, PlayerIdentityV1* actor, int previous, byte* reason,
        int length, BeforeRoleChangeProposal* proposal)
    {
        delegate* unmanaged[Cdecl]<nint, PlayerIdentityV1*, int, byte*, int, BeforeRoleChangeProposal*, int> fn =
            &GameIngress.BeforeRoleChange;
        return fn(token, actor, previous, reason, length, proposal);
    }

    private static void ExpectUnchanged(int expected, nint token, PlayerIdentityV1 actor, int previous,
        byte* reason, int length, BeforeRoleChangeProposal seed, string stage)
    {
        var proposal = seed;
        var identity = actor;
        int status = Invoke(token, &identity, previous, reason, length, &proposal);
        Check(status == expected && Equal(seed, proposal) && EqualActor(actor, identity), $"{stage}: refusal or atomic copy");
    }

    private static bool Equal(BeforeRoleChangeProposal a, BeforeRoleChangeProposal b) =>
        a.NewRole == b.NewRole && a.SpawnFlags == b.SpawnFlags && a.Cancelled == b.Cancelled;

    private static bool EqualActor(PlayerIdentityV1 a, PlayerIdentityV1 b) =>
        a.ConnectionId == b.ConnectionId && a.NetId == b.NetId && a.PlayerId == b.PlayerId &&
        a.Reserved == b.Reserved && a.Incarnation == b.Incarnation;

    private static BeforeRoleChangeEvent RetainedObserverEvent(GameHost host)
    {
        using var active = host.Plugins.EnterCallbacks();
        Check(active.Count == 2 && active[1].Owner.Id == "z-observer", "Unexpected observer owner");
        var plugin = active[1].Instance;
        Check((string?)plugin.GetType().GetProperty(nameof(BeforeRoleChangeObserver.Resolver))!.GetValue(plugin) ==
              "HostNotConfigured/HostNotConfigured", "Decision granted a live resolver or failed outside its scope");
        return (BeforeRoleChangeEvent)plugin.GetType().GetProperty(nameof(BeforeRoleChangeObserver.Retained))!
            .GetValue(plugin)!;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void Cost(nuint _, byte* id, int idBytes, byte* name, int nameBytes, ulong ns) { }

    private static void Check(bool condition, string message)
    {
        if (!condition) throw new InvalidOperationException(message);
    }
}

public sealed class BeforeRoleChangeMutator : Plugin
{
    public override void OnEnabled()
    {
        Events.Player.ChangingRole(args =>
        {
            if (args.ChangeReason == "veto") args.Cancel();
            else if (args.ChangeReason.Length != 0)
            {
                args.NewRole = RoleTypeId.ClassD;
                args.SpawnFlags = RoleSpawnFlags.All;
            }
        }, priority: 10);
        Events.Player.ChangingRole(args =>
        {
            if (args.ChangeReason.Length == 0) return;
            args.NewRole = (RoleTypeId)128;
            args.SpawnFlags = RoleSpawnFlags.ShowIntroScreen;
            args.Cancel();
            if (args.ChangeReason == "veto") throw new InvalidOperationException("intentional role handler fault");
        });
    }
}

public sealed class BeforeRoleChangeObserver : Plugin
{
    public BeforeRoleChangeEvent? Retained { get; private set; }
    public string? Resolver { get; private set; }

    public override void OnEnabled() => Events.Player.ChangingRole(args =>
    {
        string tryResult, getResult;
        try { tryResult = args.TryGetPlayer(out _).ToString(); }
        catch (GameApiUnavailableException error) { tryResult = error.Reason.ToString(); }
        try { _ = args.GetPlayer(); getResult = "resolved"; }
        catch (GameApiUnavailableException error) { getResult = error.Reason.ToString(); }
        Resolver = $"{tryResult}/{getResult}";
        Retained = args;
    });
}
