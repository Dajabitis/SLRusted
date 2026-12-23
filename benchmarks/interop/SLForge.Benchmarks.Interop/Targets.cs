using SLForge.SDK.Plugin;
using AbiReaderAlias = SLForge.SDK.Plugin.AbiReader;

namespace SLForge.Benchmarks.Interop;

/// <summary>
/// Real public legacy interop types named by the interop cases. These are
/// recorded as type identities only; no ingress, native call, marshal or
/// serialization operation is invoked by the prepared NOT COMPARABLE path.
/// The host ingress callbacks live in an internal host surface and cannot be
/// referenced from a standalone benchmark project; they are named in text only.
/// </summary>
internal static class InteropTargets
{
    public static readonly IReadOnlyDictionary<string, string> RecordedTypes =
        new Dictionary<string, string>(StringComparer.Ordinal)
        {
            ["legacyAbiWriter"] = typeof(AbiWriter).FullName!,
            ["legacyAbiReader"] = typeof(AbiReaderAlias).FullName!,
            ["legacyNativeServices"] = typeof(SlForgeNative).FullName!
        };
}
