using System.Text;
using SLForge.InProcess;
using SLForge.SDK.Plugin;

static unsafe class Program
{
    static int Main()
    {
        // Fresh local inputs and a real managed service registration; no game
        // process, external services or unmanaged addresses not owned by us.
        var plugin = Directory.CreateTempSubdirectory("slforge-managed-error-contract-");
        var assembly = typeof(ContractProbePlugin).Assembly.Location;
        var file = Path.GetFileName(assembly);
        File.Copy(assembly, Path.Combine(plugin.FullName, file));
        File.WriteAllText(Path.Combine(plugin.FullName, "plugin.json"),
            $"{{\"id\":\"abi-error-contract\",\"entryAssembly\":\"{file}\",\"entryType\":\"ContractProbePlugin\",\"apiVersion\":1}}");

        delegate* unmanaged[Cdecl]<int> start = &EntryPoint.StartHost;
        delegate* unmanaged[Cdecl]<int> stop = &EntryPoint.StopHost;
        delegate* unmanaged[Cdecl]<int, byte*, int, int> command = &EntryPoint.HostCommand;
        VerifyError(Call(ContractProbePlugin.ServiceId, "read"), "unavailable", "Host is not started");
        Require(start() == 0, "start host");
        try
        {
            var load = Encoding.UTF8.GetBytes(plugin.FullName);
            fixed (byte* path = load)
                Require(command(1, path, load.Length) == 0, "load local probe");

            var good = Call(ContractProbePlugin.ServiceId, "read");
            Require(good.Status == 0 && good.Written == 2 &&
                good.Bytes.AsSpan(0, good.Written).SequenceEqual(new byte[] { 7, 9 }), "success payload unchanged");

            VerifyError(Call("fixture.unregistered", "read"), "not_found", "service not found");
            var typed = Call(ContractProbePlugin.ServiceId, "not-ready");
            VerifyError(typed, "fixture_not_ready", ContractProbePlugin.UnavailableText);
            var shortReply = Call(ContractProbePlugin.ServiceId, "not-ready", 4);
            Require(shortReply.Status == 3 && shortReply.Written == typed.Written, "typed error size negotiation");
            VerifyError(Call(ContractProbePlugin.ServiceId, "not-ready", shortReply.Written),
                "fixture_not_ready", ContractProbePlugin.UnavailableText);
            VerifyError(Call(ContractProbePlugin.ServiceId, "ordinary-failure"),
                "internal", ContractProbePlugin.FailureText);
        }
        finally { Require(stop() == 0, "stop host"); }

        Console.WriteLine("SLFORGE_MANAGED_ABI_ERROR_CONTRACT=ok");
        return 0;
    }

    static (int Status, int Written, byte[] Bytes) Call(string service, string method, int capacity = 256)
    {
        var serviceBytes = Encoding.UTF8.GetBytes(service);
        var methodBytes = Encoding.UTF8.GetBytes(method);
        var output = new byte[capacity];
        int written = -1;
        fixed (byte* s = serviceBytes, m = methodBytes, o = output)
        {
            var args = new ManagedServiceCallArgs
            {
                ServicePtr = s, ServiceLen = serviceBytes.Length, Version = 1,
                MethodPtr = m, MethodLen = methodBytes.Length,
                ArgsPtr = null, ArgsLen = 0, OutPtr = o, OutLen = output.Length, OutWritten = &written
            };
            delegate* unmanaged[Cdecl]<ManagedServiceCallArgs*, int> invoke = &EntryPoint.ManagedServiceCall;
            int status = invoke(&args);
            return (status, written, output);
        }
    }

    static void VerifyError((int Status, int Written, byte[] Bytes) response, string code, string message)
    {
        int length = 2 * sizeof(uint) + Encoding.UTF8.GetByteCount(code) + Encoding.UTF8.GetByteCount(message);
        Require(response.Status == 1 && response.Written == length, $"error status/length: {code}");
        var reader = new AbiReader(response.Bytes.AsSpan(0, response.Written));
        Require(reader.String() == code && reader.String() == message, $"error bytes: {code}");
        reader.Finish();
    }

    static void Require(bool condition, string label)
    {
        if (!condition) throw new InvalidOperationException(label);
    }
}

public sealed class ContractProbePlugin : Plugin
{
    internal const string ServiceId = "fixture.abi-error-contract";
    internal const string UnavailableText = "Сервис ещё не готов.";
    internal const string FailureText = "Ordinary fixture service failure.";

    public override void OnEnabled() => Context.Services.Register(new ProbeService());
    public override void OnDisabled() { }

    sealed class ProbeService : ISlForgeAbiService
    {
        string ISlForgeAbiService.ServiceId => ContractProbePlugin.ServiceId;
        public uint Version => 1;
        public byte[] Call(string method, ReadOnlySpan<byte> args) => method switch
        {
            "read" => [7, 9],
            "not-ready" => throw new ServiceCallException("fixture_not_ready", UnavailableText),
            "ordinary-failure" => throw new InvalidOperationException(FailureText),
            _ => throw new KeyNotFoundException("method not found")
        };
    }
}
