using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.InProcess;
using SLForge.SDK.Plugin;

static unsafe class Program
{
    static int firstCalls, secondCalls;

    static int Main()
    {
        VerifyCleanupContract();
        VerifyServiceEventLifetime();
        VerifyNormalHostLifecycle();
        Console.WriteLine("SLFORGE_MANAGED_TERMINAL_STOP=ok");
        return 0;
    }

    static void VerifyCleanupContract()
    {
        var trace = new List<string>();
        bool attached = true, ready = false;
        int Attempt() => ManagedTerminalStop.Run(
            () =>
            {
                trace.Add("preflight");
                if (!ready) throw new InvalidOperationException("Local cleanup is not ready.");
            },
            () => { trace.Add("detach"); attached = false; },
            ("plugin unload", () =>
            {
                trace.Add("unload");
                throw new InvalidOperationException("Ordinary test-local cleanup failure.");
            }),
            ("cost sink", () => trace.Add("cost")),
            ("interest sink", () => trace.Add("interest")),
            ("interest mask sink", () => trace.Add("mask")),
            ("legacy service SDK", () => trace.Add("legacy")),
            ("negotiated service SDK", () => trace.Add("negotiated")),
            ("game SDK", () => trace.Add("game")));

        Require(Attempt() == 2 && attached && trace.SequenceEqual(["preflight"]),
            "preflight refusal must not detach or run cleanup");
        trace.Clear();
        ready = true;
        Require(Attempt() == 0 && !attached &&
            trace.SequenceEqual(["preflight", "detach", "unload", "cost", "interest",
                "mask", "legacy", "negotiated", "game"]),
            "all terminal steps must run exactly once after a cleanup error");
    }

    static void VerifyServiceEventLifetime()
    {
        var stoppingHost = new ServiceEventLifetime();
        var firstTag = stoppingHost.NewTag();
        var secondTag = stoppingHost.NewTag();
        var freshTag = new ServiceEventLifetime().NewTag();
        Require(!ReferenceEquals(firstTag, secondTag) &&
            !ServiceEventLifetime.IsTerminalTag(firstTag) &&
            !ServiceEventLifetime.IsTerminalTag(secondTag),
            "live plugin generations use distinct event tags");

        stoppingHost.Retire();
        Require(Task.Run(() =>
            ServiceEventLifetime.IsTerminalTag(firstTag) &&
            ServiceEventLifetime.IsTerminalTag(secondTag) &&
            !ServiceEventLifetime.IsTerminalTag(freshTag) &&
            !ServiceEventLifetime.IsTerminalTag(null)).GetAwaiter().GetResult(),
            "worker observes retired host tags, but not a fresh or untagged subscription");
    }

    static void VerifyNormalHostLifecycle()
    {
        delegate* unmanaged[Cdecl]<int> start = &EntryPoint.StartHost;
        delegate* unmanaged[Cdecl]<int> stop = &EntryPoint.StopHost;
        delegate* unmanaged[Cdecl]<IntPtr, IntPtr, IntPtr, int> configure = &EntryPoint.SetServiceDispatch;
        delegate* unmanaged[Cdecl]<IntPtr, ulong, byte*, int, uint, byte*, int,
            byte*, int, byte*, int, int*, int> service = &Read;

        Require(start() == 0, "start first ordinary host");
        try
        {
            Require(configure((IntPtr)service, IntPtr.Zero, (IntPtr)1) == 0, "configure first service");
            Require(Invoke().SequenceEqual(new byte[] { 1 }) && firstCalls == 1, "first owner service");
        }
        finally { Require(stop() == 0, "terminal first host stop"); }
        RequireUnavailable();
        Require(stop() == 1, "second stop finds no host");

        Require(start() == 0, "start fresh host on same owner");
        try
        {
            RequireUnavailable(); // Start alone must not revive the old dispatch.
            Require(configure((IntPtr)service, IntPtr.Zero, (IntPtr)2) == 0, "configure fresh service");
            Require(Invoke().SequenceEqual(new byte[] { 2 }) && firstCalls == 1 && secondCalls == 1,
                "fresh dispatch only");
        }
        finally { Require(stop() == 0, "terminal fresh host stop"); }
        RequireUnavailable();
    }

    static byte[] Invoke() => SlForgeNative.Invoke("fixture.ordinary", 1, "read", []);

    static void RequireUnavailable()
    {
        var before = (firstCalls, secondCalls);
        try { _ = Invoke(); }
        catch (InvalidOperationException)
        {
            Require((firstCalls, secondCalls) == before, "retired dispatch must stay unused");
            return;
        }
        throw new InvalidOperationException("stopped host unexpectedly dispatched a service");
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int Read(IntPtr context, ulong request, byte* service, int serviceLen,
        uint version, byte* method, int methodLen, byte* args, int argsLen, byte* output, int outLen,
        int* written)
    {
        // Normal SDK call with valid buffers, using an opaque fixture tag.
        if (context == (IntPtr)1) firstCalls++;
        else if (context == (IntPtr)2) secondCalls++;
        else return 2;
        if (output == null || outLen < 1 || written == null) return 2;
        output[0] = (byte)context.ToInt32();
        *written = 1;
        return 0;
    }

    static void Require(bool condition, string label)
    {
        if (!condition) throw new InvalidOperationException(label);
    }
}
