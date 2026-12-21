using SLForge.InProcess;
using System.Text;
using System.Buffers.Binary;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Fixture.StrictMethods;
using SLForge.Fixture.WireShapes;
using SLForge.SDK.Plugin;

static unsafe class Program
{
    static int legacyCalls, strictCalls, strictRetries, strictCloses;
    static ulong ownerEpoch, pendingId;
    static bool mismatch;

    static int Main()
    {
        delegate* unmanaged[Cdecl]<IntPtr, ulong, byte*, int, uint, byte*, int, byte*, int, byte*, int, int*, int> legacy = &Legacy;
        delegate* unmanaged[Cdecl]<IntPtr, uint, ulong, ulong, ulong, byte*, int, byte*, int, int*, int> strict = &Strict;
        SlForgeNative.Configure((IntPtr)legacy, IntPtr.Zero, IntPtr.Zero);
        try
        {
            using var old = new WireShapesService();
            Assert(old.ModesAsync().GetAwaiter().GetResult().Single() == SampleMode.Advanced, "legacy wrapper unavailable");
            Expect("feature_unavailable", () => { using var _ = new StrictMethods(); });
            Assert(legacyCalls == 1, "strict wrapper called legacy fallback");

            NegotiatedService.Configure((IntPtr)strict, IntPtr.Zero);
            Expect("stale_epoch", () => { using var _ = new StrictMethods(); });
            var a = new object();
            NegotiatedService.BeginScope(a);
            SlForgeNative.SubscriptionTag = a;
            using var good = new StrictMethods();
            Assert(good.Read(new Pair(41, 7)).GetAwaiter().GetResult() == new string('x', 5000) && strictCalls == 1 && strictRetries == 1,
                "strict wrapper failed bounded retry or invoked twice");

            var b = new object();
            NegotiatedService.BeginScope(b);
            SlForgeNative.SubscriptionTag = b;
            Expect("stale_epoch", () => { _ = good.Read(new Pair(41, 7)); });
            Assert(strictCalls == 1, "foreign scope entered native callback");

            NegotiatedService.EndScope(a);
            SlForgeNative.SubscriptionTag = a;
            Expect("stale_epoch", () => { _ = good.Read(new Pair(41, 7)); });
            Assert(strictCloses == 1 && strictCalls == 1, "retired scope handled a call");
            Assert(old.ModesAsync().GetAwaiter().GetResult().Single() == SampleMode.Advanced && legacyCalls == 2,
                "installing V1 changed old wrapper behavior");
            VerifyManagedLookup((IntPtr)legacy, (IntPtr)strict);
            Console.WriteLine("PASS: generated V1 opt-in, absent-feature refusal, no fallback, caller scope, retry, legacy wrapper and real PluginManager lookup/teardown");
            return 0;
        }
        finally
        {
            SlForgeNative.SubscriptionTag = null;
            NegotiatedService.Reset();
            SlForgeNative.Reset();
        }
    }

    static void VerifyManagedLookup(IntPtr legacy, IntPtr strict)
    {
        delegate* unmanaged[Cdecl]<int> start = &EntryPoint.StartHost;
        delegate* unmanaged[Cdecl]<int> stop = &EntryPoint.StopHost;
        delegate* unmanaged[Cdecl]<IntPtr, IntPtr, IntPtr, int> setLegacy = &EntryPoint.SetServiceDispatch;
        delegate* unmanaged[Cdecl]<uint, nuint, IntPtr, IntPtr, int> setStrict = &EntryPoint.SetNegotiatedServiceDispatchV1;
        delegate* unmanaged[Cdecl]<int, byte*, int, int> command = &EntryPoint.HostCommand;
        var directory = Directory.CreateTempSubdirectory("slforge-negotiation-probe-").FullName;
        var log = Path.Combine(directory, "lifecycle.log");
        var pluginPath = typeof(LifecycleProbe).Assembly.Location;
        System.Environment.SetEnvironmentVariable("SLFORGE_NEGOTIATION_FIXTURE_LOG", log);
        File.Copy(pluginPath, Path.Combine(directory, Path.GetFileName(pluginPath)));
        var wrapperPath = typeof(StrictMethods).Assembly.Location;
        File.Copy(wrapperPath, Path.Combine(directory, Path.GetFileName(wrapperPath)));
        File.WriteAllText(Path.Combine(directory, "plugin.json"),
            "{\"id\":\"negotiation\",\"entryAssembly\":\"" + Path.GetFileName(pluginPath) + "\",\"entryType\":\"LifecycleProbe\",\"apiVersion\":2}");
        var load = Encoding.UTF8.GetBytes(directory);
        var unload = Encoding.UTF8.GetBytes("negotiation");
        Assert(start() == 0, "could not start isolated PluginManager fixture");
        try
        {
            Assert(setLegacy(legacy, IntPtr.Zero, IntPtr.Zero) == 0, "legacy dispatch setup failed");
            fixed (byte* l = load, u = unload)
            {
                Assert(command(1, l, load.Length) == 0 && command(2, u, unload.Length) == 0,
                    "legacy-only host plugin load or unload failed");
                Assert(setStrict(2, (nuint)IntPtr.Size, strict, (IntPtr)1) == 1, "unknown V1 version accepted");
                Assert(setStrict(1, (nuint)IntPtr.Size, strict, (IntPtr)1) == 0, "optional V1 setter did not install");
                mismatch = true;
                Assert(command(1, l, load.Length) == 0 && command(2, u, unload.Length) == 0,
                    "schema mismatch escaped normal scoped Get");
                mismatch = false;
                pendingId = 0;
                Assert(command(1, l, load.Length) == 0 && command(2, u, unload.Length) == 0,
                    "real scoped Get or teardown failed");
            }
            Assert(File.ReadAllLines(log).SequenceEqual(new[]
                { "feature_unavailable", "disabled", "schema_mismatch", "disabled", "strict-ok", "stale_epoch" }),
                "typed normal Get errors or epoch-before-OnDisabled mismatch");
        }
        finally
        {
            System.Environment.SetEnvironmentVariable("SLFORGE_NEGOTIATION_FIXTURE_LOG", null);
            Assert(stop() == 0, "isolated PluginManager teardown failed");
        }
    }

    static void Assert(bool value, string label)
    {
        if (!value) throw new Exception(label);
    }

    static void Expect(string code, Action action)
    {
        try { action(); }
        catch (ServiceCallException error) when (error.Code == code) { return; }
        throw new Exception($"Expected {code}");
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    static int Legacy(IntPtr context, ulong request, byte* service, int serviceLen, uint version, byte* method,
        int methodLen, byte* args, int argsLen, byte* output, int outputLen, int* written)
    {
        legacyCalls++;
        if (outputLen < 8) return 2;
        var result = new Span<byte>(output, outputLen);
        BinaryPrimitives.WriteUInt32LittleEndian(result, 1);
        BinaryPrimitives.WriteInt32LittleEndian(result[4..], 1);
        *written = 8;
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    static int Strict(IntPtr context, uint operation, ulong epoch, ulong binding, ulong request,
        byte* input, int inputLen, byte* output, int outputLen, int* written)
    {
        var result = new Span<byte>(output, outputLen);
        switch (operation)
        {
            case 0:
                ownerEpoch = 5;
                BinaryPrimitives.WriteUInt64LittleEndian(result, ownerEpoch);
                *written = 8;
                return 0;
            case 1 when epoch == ownerEpoch:
                strictCloses++;
                ownerEpoch = 0;
                *written = 0;
                return 0;
            case 2 when epoch == ownerEpoch:
                if (mismatch)
                {
                    var error = new AbiWriter();
                    error.String("schema_mismatch");
                    error.String("fixture schema mismatch");
                    var bytes = error.ToArray();
                    bytes.CopyTo(result);
                    *written = bytes.Length;
                    return 1;
                }
                BinaryPrimitives.WriteUInt64LittleEndian(result, 17);
                *written = 8;
                return 0;
            case 3 when epoch == ownerEpoch && binding == 17:
                if (pendingId != request)
                {
                    strictCalls++;
                    pendingId = request;
                    *written = 5004;
                    return 3;
                }
                if (outputLen != 5004) return 2;
                strictRetries++;
                BinaryPrimitives.WriteInt32LittleEndian(result, 5000);
                result[4..5004].Fill((byte)'x');
                *written = 5004;
                return 0;
            default:
                return 2;
        }
    }
}

public sealed class LifecycleProbe : Plugin
{
    StrictMethods? service;
    static void Record(string line)
    {
        var path = System.Environment.GetEnvironmentVariable("SLFORGE_NEGOTIATION_FIXTURE_LOG");
        File.AppendAllLines(path ?? throw new InvalidOperationException("Missing fixture log"), [line]);
    }

    public override void OnEnabled()
    {
        var wrongHashFile = System.Environment.GetEnvironmentVariable("SLFORGE_NEGOTIATION_WRONG_HASH_FILE");
        if (wrongHashFile is not null)
        {
            try
            {
                using var wrong = NegotiatedService.Bind("test.slforge.exporter.strict", 1,
                    File.ReadAllText(wrongHashFile).Trim());
                _ = wrong.Invoke("read", [41, 0, 0, 0, 7, 0, 0, 0]);
                throw new Exception("Same-width reordered schema was accepted");
            }
            catch (ServiceCallException error) when (error.Code == "schema_mismatch") { Record(error.Code); }
            using var legacy = Context.Services.Get<WireShapesService>();
            if (legacy.ModesAsync().GetAwaiter().GetResult().Single() != SampleMode.Advanced)
                throw new Exception("Unrebuilt legacy SDK failed in hostfxr fixture");
            Record("legacy-ok");
        }
        try
        {
            service = Context.Services.Get<StrictMethods>();
            if (service.Read(new Pair(41, 7)).GetAwaiter().GetResult().Length != 5000) throw new Exception("Invalid strict result");
            Record("strict-ok");
        }
        catch (ServiceCallException error) { Record(error.Code); }
    }

    public override void OnDisabled()
    {
        if (service is null) { Record("disabled"); return; }
        try { _ = service.Read(new Pair(41, 7)); }
        catch (ServiceCallException error) { Record(error.Code); return; }
        throw new Exception("Retired plugin epoch invoked V1 during OnDisabled");
    }
}
