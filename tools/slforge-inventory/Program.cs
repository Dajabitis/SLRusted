using System.Diagnostics;
using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;
using System.Security.Cryptography;
using System.Text.Json;

// Metadata only: never load or execute an inspected assembly.
if (args.Length != 2)
{
    Console.Error.WriteLine("Usage: SLForge.Inventory <directory> <output.json>");
    return 2;
}

var root = Path.GetFullPath(args[0]);
if (!Directory.Exists(root))
{
    Console.Error.WriteLine("Input directory does not exist.");
    return 2;
}
var output = Path.GetFullPath(args[1]);
var results = new List<object>();
foreach (var path in Directory.EnumerateFiles(root, "*.dll", SearchOption.AllDirectories).Order())
{
    string? hash = null;
    try
    {
        using var stream = File.OpenRead(path);
        hash = Convert.ToHexString(SHA256.HashData(stream)).ToLowerInvariant();
        stream.Position = 0;
        using var pe = new PEReader(stream);
        var headers = pe.PEHeaders;
        var cor = headers.CorHeader;
        var fileVersion = FileVersionInfo.GetVersionInfo(path).FileVersion;
        if (!pe.HasMetadata || cor is null)
        {
            results.Add(new { path, sha256 = hash, fileVersion, classification = "native", machine = headers.CoffHeader.Machine.ToString() });
            continue;
        }
        var md = pe.GetMetadataReader();
        if (!md.IsAssembly)
        {
            results.Add(new { path, sha256 = hash, fileVersion, classification = "managed module", machine = headers.CoffHeader.Machine.ToString() });
            continue;
        }
        var assembly = md.GetAssemblyDefinition();
        var references = md.AssemblyReferences.Select(h =>
        {
            var reference = md.GetAssemblyReference(h);
            var key = md.GetBlobBytes(reference.PublicKeyOrToken);
            return new {
                name = md.GetString(reference.Name), version = reference.Version.ToString(),
                culture = reference.Culture.IsNil ? "neutral" : md.GetString(reference.Culture),
                publicKeyToken = Token(key, (reference.Flags & AssemblyFlags.PublicKey) != 0)
            };
        }).ToArray();
        var framework = Framework(md, assembly.GetCustomAttributes());
        results.Add(new {
            path, sha256 = hash, fileVersion,
            classification = (cor.Flags & CorFlags.ILOnly) != 0 ? "managed IL" : "mixed or native managed",
            machine = headers.CoffHeader.Machine.ToString(), corFlags = cor.Flags.ToString(),
            metadataVersion = md.MetadataVersion,
            name = md.GetString(assembly.Name), version = assembly.Version.ToString(),
            culture = assembly.Culture.IsNil ? "neutral" : md.GetString(assembly.Culture),
            publicKeyToken = Token(md.GetBlobBytes(assembly.PublicKey), true), targetFramework = framework,
            references
        });
    }
    catch (Exception ex) when (ex is BadImageFormatException or IOException or UnauthorizedAccessException or InvalidOperationException)
    {
        results.Add(new { path, sha256 = hash, classification = "unreadable or invalid PE", error = ex.Message });
    }
}
File.WriteAllText(output, JsonSerializer.Serialize(results, new JsonSerializerOptions { WriteIndented = true }));
Console.WriteLine($"Inspected {results.Count} files; wrote {output}");
return 0;

static string Token(byte[] key, bool fullKey)
{
    if (key.Length == 0) return "null";
    if (!fullKey) return Convert.ToHexString(key).ToLowerInvariant();
    var digest = SHA1.HashData(key);
    return Convert.ToHexString(digest[^8..].Reverse().ToArray()).ToLowerInvariant();
}

static string? Framework(MetadataReader md, CustomAttributeHandleCollection attributes)
{
    foreach (var handle in attributes)
    {
        var attribute = md.GetCustomAttribute(handle);
        EntityHandle type;
        if (attribute.Constructor.Kind == HandleKind.MemberReference)
            type = md.GetMemberReference((MemberReferenceHandle)attribute.Constructor).Parent;
        else if (attribute.Constructor.Kind == HandleKind.MethodDefinition)
            type = md.GetMethodDefinition((MethodDefinitionHandle)attribute.Constructor).GetDeclaringType();
        else continue;
        string name, ns;
        if (type.Kind == HandleKind.TypeReference)
        {
            var reference = md.GetTypeReference((TypeReferenceHandle)type);
            name = md.GetString(reference.Name); ns = md.GetString(reference.Namespace);
        }
        else if (type.Kind == HandleKind.TypeDefinition)
        {
            var definition = md.GetTypeDefinition((TypeDefinitionHandle)type);
            name = md.GetString(definition.Name); ns = md.GetString(definition.Namespace);
        }
        else continue;
        if (ns != "System.Runtime.Versioning" || name != "TargetFrameworkAttribute") continue;
        var blob = md.GetBlobReader(attribute.Value);
        if (blob.ReadUInt16() != 1) return null;
        return blob.ReadSerializedString();
    }
    return null;
}
