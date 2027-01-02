extern alias sdk;
using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.Metadata.Ecma335;
using System.Reflection.PortableExecutable;
using System.Runtime.Loader;
using LabApi.Features.Console;

namespace SLForge.LabApi;

/// <summary>
/// The plugins and their libraries. References to the game go to the stand-in assemblies, whatever
/// their version. Files are read into memory, so they can be replaced while the server runs.
/// </summary>
internal sealed class PluginAssemblies : AssemblyLoadContext
{
    /// <summary>The game's assemblies as the bridge has them, by one type of each.</summary>
    private static readonly Dictionary<string, Assembly> Game = new Type[]
    {
        typeof(UnityEngine.Object), typeof(UnityEngine.UIElements.Length), typeof(UnityEngine.TextAnchor), typeof(UnityEngine.AudioClip),
        typeof(UnityEngine.Physics), typeof(MEC.Timing),
        typeof(TMPro.TMP_InputField),
        typeof(Mirror.NetworkBehaviour), typeof(CommandSystem.ICommand), typeof(ReferenceHub), typeof(Logger),
        typeof(MapGeneration.Holidays.HolidayType), typeof(YamlDotNet.Serialization.ISerializer), typeof(NorthwoodLib.Pools.StringBuilderPool),
    }.ToDictionary(type => type.Assembly.GetName().Name!, type => type.Assembly, StringComparer.OrdinalIgnoreCase);

    public static bool IsStandIn(Assembly assembly) => Game.ContainsValue(assembly);

    private readonly Dictionary<string, string> _files = new(StringComparer.OrdinalIgnoreCase);

    public PluginAssemblies(IEnumerable<string> files) : base("LabAPI plugins", isCollectible: true)
    {
        // The first folder wins.
        foreach (string file in files)
            _files.TryAdd(Path.GetFileNameWithoutExtension(file), file);
    }

    protected override Assembly? Load(AssemblyName name)
    {
        if (Game.TryGetValue(name.Name!, out Assembly? game))
            return game;
        if (string.Equals(name.Name, HarmonyPatches.AssemblyName, StringComparison.OrdinalIgnoreCase))
            return HarmonyPatches.Load();
        return _files.TryGetValue(name.Name!, out string? file) ? Read(file) : null;
    }

    /// <summary>Loads a plugin, or returns it when another one has pulled it in as a library.</summary>
    public Assembly Open(string file)
    {
        string name = AssemblyName.GetAssemblyName(file).Name!;
        return Assemblies.FirstOrDefault(loaded => loaded.GetName().Name == name) ?? Read(file);
    }

    private Assembly Read(string file)
    {
        byte[] image = File.ReadAllBytes(file);
        GiveOwnId(image);
        using MemoryStream stream = new(image, writable: false);
        return LoadFromStream(stream);
    }

    /// <summary>
    /// Harmony remembers a patch by the id of its module. After a reload the old copy of a plugin may still be in
    /// memory, and with the same id Harmony would take either of them.
    /// </summary>
    private static void GiveOwnId(byte[] image)
    {
        using PEReader file = new(new MemoryStream(image, writable: false));
        MetadataReader reader = file.GetMetadataReader();
        Guid id = reader.GetGuid(reader.GetModuleDefinition().Mvid);
        Span<byte> metadata = image.AsSpan(file.PEHeaders.MetadataStartOffset, file.PEHeaders.MetadataSize);
        int at = metadata.IndexOf(id.ToByteArray());
        Guid.NewGuid().TryWriteBytes(metadata[at..]);
    }

    /// <summary>What the assembly uses of the game that the stand-ins lack. Reaching one of these throws.</summary>
    public static unsafe List<string> Missing(Assembly assembly)
    {
        if (!assembly.TryGetRawMetadata(out byte* blob, out int length))
            return [];
        MetadataReader reader = new(blob, length);
        SortedSet<string> missing = new(StringComparer.Ordinal);
        foreach (MemberReferenceHandle handle in reader.MemberReferences)
        {
            MemberReference member = reader.GetMemberReference(handle);
            if (NameOf(reader, member.Parent) is not { } type)
                continue;
            try
            {
                if (assembly.ManifestModule.ResolveMember(MetadataTokens.GetToken(handle)) is { } found
                    && (found.IsDefined(typeof(UnityEngine.NotYetAttribute), false) || found.DeclaringType?.IsDefined(typeof(UnityEngine.NotYetAttribute), false) == true))
                    missing.Add($"{type}.{reader.GetString(member.Name)}");
            }
            catch (Exception e) when (e is MissingMemberException or TypeLoadException or FileNotFoundException)
            {
                missing.Add($"{type}.{reader.GetString(member.Name)}");
            }
            // It depends on the type arguments of its user, which are not known here.
            catch (Exception e) when (e is BadImageFormatException or ArgumentException or NotSupportedException) { }
        }
        return [.. missing];
    }

    /// <summary>Whether the assembly uses one of these members. Fields have to be kept up to date for it.</summary>
    /// <param name="type">As <see cref="NameOf"/> names it.</param>
    public static unsafe bool Reads(Assembly assembly, string type, params string[] members)
    {
        if (!assembly.TryGetRawMetadata(out byte* blob, out int length))
            return false;
        MetadataReader reader = new(blob, length);
        return reader.MemberReferences.Select(reader.GetMemberReference)
            .Any(member => members.Contains(reader.GetString(member.Name)) && NameOf(reader, member.Parent) == type);
    }

    /// <summary>The name of a type in one of the game's assemblies; null for any other.</summary>
    private static string? NameOf(MetadataReader reader, EntityHandle handle)
    {
        if (handle.Kind != HandleKind.TypeReference)
            return null;
        TypeReference type = reader.GetTypeReference((TypeReferenceHandle)handle);
        string name = reader.GetString(type.Name);
        if (type.ResolutionScope.Kind == HandleKind.TypeReference)
            return NameOf(reader, type.ResolutionScope) is { } parent ? $"{parent}.{name}" : null;
        if (type.ResolutionScope.Kind != HandleKind.AssemblyReference)
            return null;
        AssemblyReference assembly = reader.GetAssemblyReference((AssemblyReferenceHandle)type.ResolutionScope);
        string from = reader.GetString(assembly.Name);
        bool isGame = Game.ContainsKey(from) || from.StartsWith("Unity", StringComparison.Ordinal)
            || from.StartsWith("Assembly-CSharp", StringComparison.Ordinal);
        return isGame ? name : null;
    }
}
