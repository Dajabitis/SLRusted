using System.Buffers.Binary;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Host.Game;
using SLForge.SDK.Plugin;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    private const int MaxServiceFrame = 1024 * 1024;
    private const int MaxServiceName = 128;

    [StructLayout(LayoutKind.Sequential)]
    private struct ServiceCallInputs
    {
        public byte* Service;
        public int ServiceBytes;
        public uint Version;
        public byte* Method;
        public int MethodBytes;
        public byte* Payload;
        public int PayloadBytes;
        public byte* Output;
        public int OutputBytes;
        public int* Written;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int CallGameService(nint token, void* request)
    {
        var call = (ServiceCallInputs*)request;
        if (call == null || call->Written == null) return 2;
        *call->Written = 0;
        if (call->Service == null || call->ServiceBytes is < 1 or > MaxServiceName ||
            call->Method == null || call->MethodBytes is < 1 or > MaxServiceName ||
            call->Version == 0 || call->PayloadBytes is < 0 or > MaxServiceFrame ||
            (call->PayloadBytes != 0 && call->Payload == null) ||
            call->Output == null || call->OutputBytes is < 0 or > MaxServiceFrame)
            return 2;

        try
        {
            if (!ManagedEventOwner.TryEnter(token, out var owner)) return 2;
            try
            {
                if (owner.ManagedServices is not { } services) return 2;
                string service = WireText.StrictUtf8.GetString(new ReadOnlySpan<byte>(call->Service, call->ServiceBytes));
                string method = WireText.StrictUtf8.GetString(new ReadOnlySpan<byte>(call->Method, call->MethodBytes));
                if (!ManagedServiceRegistry.ValidName(service) || !ManagedServiceRegistry.ValidName(method))
                    return 2;
                byte[] result = services.Call(service, call->Version, method,
                    new ReadOnlySpan<byte>(call->Payload, call->PayloadBytes));
                if (result.Length > call->OutputBytes) return 2;
                result.AsSpan().CopyTo(new Span<byte>(call->Output, call->OutputBytes));
                *call->Written = result.Length;
                return 0;
            }
            catch (ServiceCallException error) { return WriteServiceError(call, error.Code, error.Message); }
            catch (Exception error)
            {
                LogError("managed service failed", error);
                return WriteServiceError(call, "internal", "Managed service failed.");
            }
            finally { owner.Exit(); }
        }
        catch (Exception) { return 2; }
    }

    private static int WriteServiceError(ServiceCallInputs* call, string code, string message)
    {
        const int lengthBytes = sizeof(uint);
        if (code.Length > MaxServiceFrame || message.Length > MaxServiceFrame) return 2;
        int codeBytes = WireText.StrictUtf8.GetByteCount(code);
        int messageBytes = WireText.StrictUtf8.GetByteCount(message);
        int required = 2 * lengthBytes + codeBytes + messageBytes;
        if (required > call->OutputBytes) return 2;
        Span<byte> output = new(call->Output, required);
        BinaryPrimitives.WriteUInt32LittleEndian(output, (uint)codeBytes);
        WireText.StrictUtf8.GetBytes(code, output[lengthBytes..]);
        int messageOffset = lengthBytes + codeBytes;
        BinaryPrimitives.WriteUInt32LittleEndian(output[messageOffset..], (uint)messageBytes);
        WireText.StrictUtf8.GetBytes(message, output[(messageOffset + lengthBytes)..]);
        *call->Written = required;
        return 1;
    }
}
