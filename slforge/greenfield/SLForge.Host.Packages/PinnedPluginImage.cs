using SLForge.Host.Loader;
using SLForge.PackageModel;

namespace SLForge.Host.Packages;

internal static class PinnedPluginImage
{
    internal static PluginImageSource Bind(EmbeddedAssemblyPlan plan, Manifest manifest, Type pluginContract)
    {
        return new PluginImageSource(plan.CreateContext, context =>
        {
            Type entryType = plan.LoadEntry(context).GetType(manifest.EntryType, throwOnError: true)!;
            if (!pluginContract.IsAssignableFrom(entryType) || entryType.IsAbstract ||
                entryType.ContainsGenericParameters || entryType.GetConstructor(Type.EmptyTypes) is null)
                throw new InvalidDataException("Entry must be a concrete plugin with a public parameterless constructor.");
            return entryType;
        }) { DeclaredId = manifest.Id, RequiredIds = [.. manifest.Dependencies ?? []] };
    }
}
