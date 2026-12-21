using SLForge.Host.Loader;
using SLForge.PackageModel;

namespace SLForge.Host.Packages;

public static class EmbeddedPackages
{
    /// <summary>Capture one pinned standalone plugin and its private dependency closure from an authorized flat scope.</summary>
    public static PluginImageSource CaptureStandalone(string scope, string id, string expectedSha256, Type pluginContract)
    {
        ArgumentNullException.ThrowIfNull(pluginContract);
        if (expectedSha256 is not { Length: 64 } || !expectedSha256.All(Uri.IsHexDigit))
            throw new ArgumentException("Expected a complete SHA-256 digest.", nameof(expectedSha256));
        var snapshot = EmbeddedScopeSnapshot.Capture(scope);
        var matches = snapshot.Plugins.Where(entry => StringComparer.Ordinal.Equals(entry.Manifest.Id, id)).ToArray();
        if (matches.Length != 1)
            throw new InvalidDataException($"Expected one embedded plugin with ID '{id}', found {matches.Length}.");
        var selected = matches[0];
        if (!StringComparer.OrdinalIgnoreCase.Equals(selected.Digest, expectedSha256))
            throw new InvalidDataException($"Embedded entry image digest differs for '{id}'.");
        if (selected.Manifest.Dependencies is { Length: > 0 })
            throw new InvalidDataException("This single-plugin admission cannot satisfy cross-plugin dependencies.");

        return Bind(scope, selected, snapshot.Dependencies, EmbeddedAssemblyPlan.ReadTrustedContracts(pluginContract.Assembly), pluginContract);
    }

    internal static PluginImageSource Bind(string scope, EmbeddedScopeSnapshot.Entry selected, EmbeddedDependencyCatalog dependencies,
        IReadOnlyDictionary<string, EmbeddedAssemblyPlan.Trusted> contracts, Type pluginContract)
    {
        using var entryImage = selected.OpenImage();
        var plan = EmbeddedAssemblyPlan.Create(entryImage, dependencies, contracts);
        EmbeddedScopeSnapshot.VerifyUnchangedEntry(scope, selected);
        return PinnedPluginImage.Bind(plan, selected.Manifest, pluginContract);
    }
}
