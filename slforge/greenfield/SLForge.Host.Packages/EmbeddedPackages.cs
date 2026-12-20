using SLForge.Host.Loader;
using SLForge.InProcess;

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

        var contracts = EmbeddedAssemblyPlan.ReadTrustedContracts(pluginContract.Assembly);
        using var entryImage = selected.OpenImage();
        var plan = EmbeddedAssemblyPlan.Create(entryImage, snapshot.Dependencies, contracts);
        EmbeddedScopeSnapshot.VerifyUnchangedEntry(scope, selected);
        string entryName = selected.Manifest.EntryType;
        return new PluginImageSource(plan.CreateContext, context =>
        {
            Type entryType = plan.LoadEntry(context).GetType(entryName, throwOnError: true)!;
            if (!pluginContract.IsAssignableFrom(entryType) || entryType.IsAbstract ||
                entryType.ContainsGenericParameters || entryType.GetConstructor(Type.EmptyTypes) is null)
                throw new InvalidDataException("Embedded entry must be a concrete plugin with a public parameterless constructor.");
            return entryType;
        }) { DeclaredId = selected.Manifest.Id };
    }
}
