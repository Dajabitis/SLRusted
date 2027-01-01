using System.Diagnostics;
using System.Text;
using SLForge.SDK.Plugin;

namespace SLForge.Greenfield.Game;

internal sealed unsafe class NativePluginCost
{
    // The Rust CostRegistry accepts at most 128 UTF-8 bytes for each borrowed name.
    private const int MaxNameBytes = 128;
    /// <summary>Before the id of a plugin whose methods are reported. Its own time holds theirs.</summary>
    private const string MethodsPrefix = "SLForge/";
    private readonly Dictionary<string, string> methodOwners = new(StringComparer.Ordinal);
    private nuint token;
    private delegate* unmanaged[Cdecl]<nuint, byte*, int, byte*, int, ulong, void> sink;

    internal bool IsBound => sink != null;

    internal GameOwnerStatus Bind(nuint costToken, delegate* unmanaged[Cdecl]<nuint, byte*, int, byte*, int, ulong, void> callback)
    {
        if (costToken == 0 || callback == null) return GameOwnerStatus.InvalidOutput;
        if (IsBound) return GameOwnerStatus.AlreadyBound;
        token = costToken;
        sink = callback;
        PluginCosts.Sink = RecordInner;
        return GameOwnerStatus.Ok;
    }

    internal void Revoke()
    {
        if (PluginCosts.Sink == RecordInner) PluginCosts.Sink = null;
        sink = null;
        token = 0;
    }

    private void RecordInner(string plugin, string operation, long ticks) => Send(plugin, operation, ticks);

    internal void Record(string plugin, string operation, long started)
    {
        Send(plugin, operation, Stopwatch.GetTimestamp() - started);
        while (MethodCosts.TryTake(started, out string method, out long ticks))
        {
            if (!methodOwners.TryGetValue(plugin, out string? owner))
                methodOwners[plugin] = owner = MethodsPrefix + plugin;
            Send(owner, method, ticks);
        }
    }

    private void Send(string plugin, string operation, long elapsed)
    {
        UInt128 nanos = elapsed <= 0 ? UInt128.Zero : (UInt128)(ulong)elapsed * 1_000_000_000u / (ulong)Stopwatch.Frequency;
        ulong elapsedNs = nanos > ulong.MaxValue ? ulong.MaxValue : (ulong)nanos;
        var callback = sink;
        if (callback == null) throw new InvalidOperationException("Native cost attribution is not bound.");

        Span<byte> id = stackalloc byte[MaxNameBytes];
        Span<byte> name = stackalloc byte[MaxNameBytes];
        if (!Encoding.UTF8.TryGetBytes(plugin, id, out int idLength) ||
            !Encoding.UTF8.TryGetBytes(operation, name, out int nameLength))
        {
            // Let the same native registry count the rejection, rather than losing it in managed code.
            callback(token, null, 0, null, 0, elapsedNs);
            return;
        }

        fixed (byte* idBytes = id, nameBytes = name)
            callback(token, idBytes, idLength, nameBytes, nameLength, elapsedNs);
    }
}
