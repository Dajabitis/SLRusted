using System;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

internal enum BindResult { Ok, BadExtent, UnsupportedMajor, WrongPlatform, MissingRequired }

internal static unsafe class NativeServicesBinding
{
    // Trusted provider only. The entire advertised buffer is immutable through both header and body copies.
    // Its context and callbacks outlive this generation's last call.
    internal static BindResult Bind(void* address, nuint extent, out Services services)
    {
        services = default;
        if (RuntimeInformation.ProcessArchitecture != Architecture.X64 || !BitConverter.IsLittleEndian)
            return BindResult.WrongPlatform;
        if (address == null || extent < 8)
            return BindResult.BadExtent;

        uint* header = stackalloc uint[2];
        Buffer.MemoryCopy(address, header, 8L, 8L);
        uint bytes = header[0];
        if (bytes < 8 || bytes > extent || (bytes & 7) != 0)
            return BindResult.BadExtent;
        if (header[1] != Services.ContractMajor)
            return BindResult.UnsupportedMajor;

        // A shorter provider need not own a full current Services object.
        // Copy only its advertised complete slots into the zero-initialized local.
        Services local = default;
        uint used = Math.Min(bytes, (uint)sizeof(Services));
        Buffer.MemoryCopy(address, &local, (long)sizeof(Services), (long)used);
        local.Bytes = used;
        if (!local.HasRequired)
            return BindResult.MissingRequired;
        services = local;
        return BindResult.Ok;
    }
}
