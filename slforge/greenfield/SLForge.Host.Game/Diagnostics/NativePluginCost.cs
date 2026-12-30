using System.Diagnostics;
using System.Text;

namespace SLForge.Greenfield.Game;

internal sealed unsafe class NativePluginCost
{
    // The Rust CostRegistry accepts at most 128 UTF-8 bytes for each borrowed name.
    private const int MaxNameBytes = 128;
    private nuint token;
    private delegate* unmanaged[Cdecl]<nuint, byte*, int, byte*, int, ulong, void> sink;

    internal bool IsBound => sink != null;

    internal GameOwnerStatus Bind(nuint costToken, delegate* unmanaged[Cdecl]<nuint, byte*, int, byte*, int, ulong, void> callback)
    {
        if (costToken == 0 || callback == null) return GameOwnerStatus.InvalidOutput;
        if (IsBound) return GameOwnerStatus.AlreadyBound;
        token = costToken;
        sink = callback;
        return GameOwnerStatus.Ok;
    }

    internal void Revoke()
    {
        sink = null;
        token = 0;
    }

    internal void Record(string plugin, string operation, long started)
    {
        long elapsed = Stopwatch.GetTimestamp() - started;
        UInt128 nanos = elapsed <= 0 ? UInt128.Zero : (UInt128)(ulong)elapsed * 1_000_000_000u / (ulong)Stopwatch.Frequency;
        ulong elapsedNs = nanos > ulong.MaxValue ? ulong.MaxValue : (ulong)nanos;
        var callback = sink;
        if (callback == null) throw new InvalidOperationException("Native cost attribution is not bound.");

        Span<byte> id = stackalloc byte[MaxNameBytes];
        Span<byte> name = stackalloc byte[MaxNameBytes];
        if (!Encoding.UTF8.TryGetBytes(plugin, id, out int idLength) ||
            !TryEncodeOperation(operation, name, out int nameLength))
        {
            // Let the same native registry count the rejection, rather than losing it in managed code.
            callback(token, null, 0, null, 0, elapsedNs);
            return;
        }

        fixed (byte* idBytes = id, nameBytes = name)
            callback(token, idBytes, idLength, nameBytes, nameLength, elapsedNs);
    }

    private static bool TryEncodeOperation(string operation, Span<byte> destination, out int bytesWritten)
    {
        if (!ReferenceEquals(operation, "firearm_ads_changed"))
            return Encoding.UTF8.TryGetBytes(operation, destination, out bytesWritten);

        ReadOnlySpan<byte> label = "firearm_ads_changed"u8;
        if (!label.TryCopyTo(destination))
        {
            bytesWritten = 0;
            return false;
        }

        bytesWritten = label.Length;
        return true;
    }
}
