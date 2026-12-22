using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;
using System.Text;

namespace SLForge.ManifestTool;

// Walk ECMA-335 metadata from the output and the project's compiler references only.
// No plugin, dependency, module initializer, attribute or constructor is executed.
internal sealed class PluginTypeMetadata : IDisposable
{
    private const int MaxDepth = 128;
    private const string SdkName = "SLForge.SDK";
    private const string PluginName = "SLForge.SDK.Plugin.Plugin";
    private static readonly StringComparer Paths = OperatingSystem.IsWindows()
        ? StringComparer.OrdinalIgnoreCase : StringComparer.Ordinal;
    private readonly Dictionary<string, Image> images = new(Paths);
    private readonly Dictionary<string, List<(string Path, AssemblyName Identity)>> references =
        new(StringComparer.OrdinalIgnoreCase);
    private readonly Image output;
    private readonly Image sdk;
    private readonly TypeDefinitionHandle plugin;

    public PluginTypeMetadata(string assemblyPath, IEnumerable<string> compilerReferences)
    {
        try
        {
            output = Open(assemblyPath);
            foreach (var path in compilerReferences.Distinct(Paths))
            {
                if (Paths.Equals(path, assemblyPath)) continue;
                // AssemblyName reads the PE identity; it does not bind or load it.
                var identity = AssemblyName.GetAssemblyName(path);
                if (identity.Name is not { } name)
                    throw new InvalidDataException($"No assembly identity in compiler reference '{path}'.");
                if (!references.TryGetValue(name, out var group))
                    references.Add(name, group = []);
                group.Add((path, identity));
            }
            if (!references.TryGetValue(SdkName, out var sdkMatches) || sdkMatches.Count != 1)
                throw new InvalidDataException("Expected exactly one SLForge.SDK compiler reference.");
            sdk = Open(sdkMatches[0].Path);
            if (!sdk.Types.TryGetValue(PluginName, out plugin))
                throw new InvalidDataException($"The referenced SLForge.SDK does not define {PluginName}.");
        }
        catch
        {
            Dispose();
            throw;
        }
    }

    public string Select(string? requested, bool manual)
    {
        if (requested is not null)
        {
            if (!output.Types.TryGetValue(requested, out var type) ||
                !CanConstruct(output, type, requirePublic: !manual) || !IsPlugin(type))
                throw new InvalidDataException($"Entry type '{requested}' is not an eligible concrete, closed SLForge plugin with a public parameterless constructor in the output assembly.");
            return requested;
        }

        var eligible = new List<string>();
        foreach (var (name, type) in output.Types.OrderBy(e => e.Key, StringComparer.Ordinal))
        {
            if (!CanConstruct(output, type, requirePublic: true)) continue;
            try
            {
                if (IsPlugin(type)) eligible.Add(name);
            }
            catch (InvalidDataException error)
            {
                throw new InvalidDataException($"Cannot determine eligibility of '{name}': {error.Message} Resolve the compiler reference or specify SLForgePluginEntryType.", error);
            }
        }
        return eligible.Count switch
        {
            1 => eligible[0],
            0 => throw new InvalidDataException("No eligible public SLForge plugin entry type in the output assembly."),
            _ => throw new InvalidDataException($"Multiple eligible SLForge plugin entry types: {string.Join(", ", eligible)}. Set SLForgePluginEntryType to the exact full name.")
        };
    }

    private static bool CanConstruct(Image image, TypeDefinitionHandle handle, bool requirePublic)
    {
        var md = image.Reader;
        var definition = md.GetTypeDefinition(handle);
        if ((definition.Attributes & (TypeAttributes.Abstract | TypeAttributes.Interface)) != 0)
            return false;
        for (var current = handle; !current.IsNil; )
        {
            // Name construction already validated that the enclosing chain is finite.
            var enclosing = md.GetTypeDefinition(current);
            if (enclosing.GetGenericParameters().Count != 0) return false;
            if (requirePublic &&
                (enclosing.Attributes & TypeAttributes.VisibilityMask) !=
                (enclosing.IsNested ? TypeAttributes.NestedPublic : TypeAttributes.Public))
                return false;
            current = enclosing.GetDeclaringType();
        }
        foreach (var methodHandle in definition.GetMethods())
        {
            var method = md.GetMethodDefinition(methodHandle);
            if (md.GetString(method.Name) != ".ctor" ||
                (method.Attributes & MethodAttributes.MemberAccessMask) != MethodAttributes.Public ||
                (method.Attributes & MethodAttributes.Static) != 0)
                continue;
            var signature = md.GetBlobReader(method.Signature);
            var header = signature.ReadSignatureHeader();
            if (header.Kind == SignatureKind.Method && header.IsInstance && !header.IsGeneric &&
                header.CallingConvention == SignatureCallingConvention.Default &&
                signature.ReadCompressedInteger() == 0 &&
                signature.ReadSignatureTypeCode() == SignatureTypeCode.Void &&
                signature.RemainingBytes == 0)
                return true;
        }
        return false;
    }

    private bool IsPlugin(TypeDefinitionHandle start)
    {
        var seen = new HashSet<(Image, TypeDefinitionHandle)>();
        (Image Image, TypeDefinitionHandle Type) current = (output, start);
        while (seen.Count < MaxDepth && seen.Add(current))
        {
            if (ReferenceEquals(current.Image, sdk) && current.Type == plugin) return true;
            var parent = current.Image.Reader.GetTypeDefinition(current.Type).BaseType;
            if (parent.IsNil) return false;
            current = ResolveParent(current.Image, parent);
        }
        throw new InvalidDataException("Cyclic or excessively deep inheritance metadata.");
    }

    private (Image, TypeDefinitionHandle) ResolveParent(Image image, EntityHandle handle)
    {
        var md = image.Reader;
        if (handle.Kind == HandleKind.TypeSpecification)
        {
            // The ancestry of a constructed generic uses its named definition;
            // the arguments don't change its base type's assembly or name.
            var signature = md.GetBlobReader(md.GetTypeSpecification((TypeSpecificationHandle)handle).Signature);
            if (signature.ReadSignatureTypeCode() != SignatureTypeCode.GenericTypeInstance ||
                signature.ReadSignatureTypeCode() != SignatureTypeCode.TypeHandle)
                throw new InvalidDataException("Unsupported generic base type metadata.");
            handle = signature.ReadTypeHandle();
            if (signature.ReadCompressedInteger() <= 0 || signature.RemainingBytes == 0)
                throw new InvalidDataException("Missing generic base type arguments.");
        }
        if (handle.Kind == HandleKind.TypeDefinition && !handle.IsNil)
            return (image, (TypeDefinitionHandle)handle);
        if (handle.Kind != HandleKind.TypeReference || handle.IsNil)
            throw new InvalidDataException("Unsupported base type metadata.");

        var parts = new Stack<string>();
        var next = handle;
        for (var depth = 0; depth < MaxDepth; depth++)
        {
            var reference = md.GetTypeReference((TypeReferenceHandle)next);
            parts.Push(Escape(md.GetString(reference.Name)));
            next = reference.ResolutionScope;
            if (next.Kind == HandleKind.TypeReference && !next.IsNil) continue;
            var ns = md.GetString(reference.Namespace);
            var name = (ns.Length == 0 ? "" : Escape(ns) + ".") + string.Join("+", parts);
            var containing = next.Kind switch
            {
                HandleKind.ModuleDefinition when !next.IsNil => image,
                HandleKind.AssemblyReference when !next.IsNil => ResolveAssembly(image, (AssemblyReferenceHandle)next),
                _ => throw new InvalidDataException($"Unsupported resolution scope for '{name}'.")
            };
            return ResolveDefinition(containing, name);
        }
        throw new InvalidDataException("Cyclic or excessively deep nested type references.");
    }

    private (Image, TypeDefinitionHandle) ResolveDefinition(Image containing, string name)
    {
        var seen = new HashSet<Image>();
        while (seen.Count < MaxDepth && seen.Add(containing))
        {
            if (containing.Types.TryGetValue(name, out var definition)) return (containing, definition);
            // Follow an unambiguous top-level assembly forwarder. Do not guess
            // at missing, nested-forwarded or separate netmodule definitions.
            var md = containing.Reader;
            var forwarders = md.ExportedTypes.Select(md.GetExportedType).Where(type =>
                type.IsForwarder && type.Implementation.Kind == HandleKind.AssemblyReference &&
                Qualified(md.GetString(type.Namespace), md.GetString(type.Name)) == name).ToArray();
            if (forwarders.Length != 1)
                throw new InvalidDataException($"Cannot resolve type '{name}' in '{containing.Identity.Name}'.");
            containing = ResolveAssembly(containing, (AssemblyReferenceHandle)forwarders[0].Implementation);
        }
        throw new InvalidDataException($"Cyclic or excessively deep type forwarding for '{name}'.");
    }

    private Image ResolveAssembly(Image owner, AssemblyReferenceHandle handle)
    {
        var expected = owner.Reader.GetAssemblyReference(handle).GetAssemblyName();
        if (SameIdentity(owner.Identity, expected)) return owner;
        if (SameIdentity(output.Identity, expected)) return output;
        if (expected.Name is { } name && references.TryGetValue(name, out var group))
        {
            var matches = group.Where(candidate => SameIdentity(candidate.Identity, expected)).ToArray();
            if (matches.Length == 1)
            {
                var image = Open(matches[0].Path);
                if (SameIdentity(image.Identity, expected)) return image;
            }
        }
        throw new InvalidDataException($"Missing or ambiguous compiler reference for '{expected.FullName}'.");
    }

    private static bool SameIdentity(AssemblyName a, AssemblyName b) =>
        StringComparer.OrdinalIgnoreCase.Equals(a.Name, b.Name) && Equals(a.Version, b.Version) &&
        StringComparer.OrdinalIgnoreCase.Equals(a.CultureName ?? "", b.CultureName ?? "") &&
        (a.GetPublicKeyToken() ?? []).AsSpan().SequenceEqual(b.GetPublicKeyToken() ?? []);

    private Image Open(string path)
    {
        if (images.TryGetValue(path, out var image)) return image;
        image = new Image(path);
        images.Add(path, image);
        return image;
    }

    private static string Qualified(string ns, string name) =>
        ns.Length == 0 ? Escape(name) : Escape(ns) + "." + Escape(name);

    private static string Escape(string name)
    {
        var escaped = new StringBuilder(name.Length);
        foreach (var c in name)
        {
            if (c is '\\' or '+' or ',' or '[' or ']' or '&' or '*') escaped.Append('\\');
            escaped.Append(c);
        }
        return escaped.ToString();
    }

    public void Dispose()
    {
        foreach (var image in images.Values) image.Dispose();
    }

    private sealed class Image : IDisposable
    {
        private readonly PEReader pe;
        private Dictionary<string, TypeDefinitionHandle>? types;
        public MetadataReader Reader { get; }
        public AssemblyName Identity { get; }
        public Dictionary<string, TypeDefinitionHandle> Types =>
            types ??= Reader.TypeDefinitions.ToDictionary(TypeName, StringComparer.Ordinal);

        public Image(string path)
        {
            pe = new PEReader(File.OpenRead(path));
            try
            {
                if (!pe.HasMetadata) throw new InvalidDataException($"Expected a managed PE at '{path}'.");
                Reader = pe.GetMetadataReader(MetadataReaderOptions.None);
                if (!Reader.IsAssembly) throw new InvalidDataException($"Expected managed assembly metadata at '{path}'.");
                Identity = Reader.GetAssemblyDefinition().GetAssemblyName();
            }
            catch
            {
                pe.Dispose();
                throw;
            }
        }

        private string TypeName(TypeDefinitionHandle start)
        {
            var parts = new Stack<string>();
            var current = start;
            for (var depth = 0; depth < MaxDepth; depth++)
            {
                var definition = Reader.GetTypeDefinition(current);
                parts.Push(Escape(Reader.GetString(definition.Name)));
                current = definition.GetDeclaringType();
                if (!current.IsNil) continue;
                var ns = Reader.GetString(definition.Namespace);
                return (ns.Length == 0 ? "" : Escape(ns) + ".") + string.Join("+", parts);
            }
            throw new InvalidDataException("Cyclic or excessively deep type definitions.");
        }

        public void Dispose() => pe.Dispose();
    }
}
