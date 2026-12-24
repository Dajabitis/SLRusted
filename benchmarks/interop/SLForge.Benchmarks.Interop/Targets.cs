using SLForge.SDK.Plugin;
using AbiReaderAlias = SLForge.SDK.Plugin.AbiReader;

namespace SLForge.Benchmarks.Interop;

/// <summary>
/// Real public legacy interop types used by the interop harness. The
/// marshalling and framed-serialization cases invoke AbiWriter/AbiReader
/// directly. The host ingress callbacks live in an internal host surface and
/// cannot be referenced from a standalone benchmark project, so those cases
/// remain NOT RUN; no NextGen ABI/wire type exists.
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
