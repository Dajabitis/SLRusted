using SLForge.PackageModel;
using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;
using SLForge.SDK.Plugin;

namespace SLForge.InProcess;

internal static class SidecarSdkReference
{
    internal static readonly Assembly CurrentAssembly = typeof(Plugin).Assembly;
    private static readonly AssemblyName CurrentName = CurrentAssembly.GetName();
    private static readonly EmbeddedDependencyCatalog.Identity CurrentIdentity =
        EmbeddedDependencyCatalog.MakeIdentity(CurrentName);

    internal static bool IsSdk(string? name) =>
        StringComparer.OrdinalIgnoreCase.Equals(name, CurrentName.Name);

    internal static void ValidateEntry(string path)
    {
        using var stream = File.OpenRead(path);
        using var image = new PEReader(stream);
        if (!image.HasMetadata)
            throw new BadImageFormatException("Plugin entry has no managed assembly metadata.", path);
        var metadata = image.GetMetadataReader();
        foreach (var handle in metadata.AssemblyReferences)
        {
            var reference = metadata.GetAssemblyReference(handle);
            string name = metadata.GetString(reference.Name);
            if (!IsSdk(name))
                continue;
            var identity = new AssemblyName
            {
                Name = name,
                Version = reference.Version,
                CultureName = reference.Culture.IsNil ? null : metadata.GetString(reference.Culture),
            };
            if (!reference.PublicKeyOrToken.IsNil)
            {
                byte[] key = metadata.GetBlobBytes(reference.PublicKeyOrToken);
                if ((reference.Flags & AssemblyFlags.PublicKey) != 0)
                    identity.SetPublicKey(key);
                else
                    identity.SetPublicKeyToken(key);
            }
            RequireCurrent(identity);
        }
    }

    internal static void RequireCurrent(AssemblyName requested)
    {
        if (EmbeddedDependencyCatalog.MakeIdentity(requested) != CurrentIdentity)
            throw new FileLoadException(
                $"Incompatible SLForge SDK reference: {requested.FullName}. This Host requires {CurrentName.FullName}. " +
                "Recompile the plugin against the current SLForge SDK.");
    }
}
