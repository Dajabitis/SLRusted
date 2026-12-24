using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;

namespace SLForge.LabApi.Scanner;

internal enum AssemblyKind
{
    /// <summary>.NET, which the plugin finds in our runtime.</summary>
    System,
    /// <summary>The game's, Unity's and LabAPI's, which a bridge has to stand in for.</summary>
    Game,
    /// <summary>Everything a plugin brings along.</summary>
    Library,
}

/// <summary>Sorts assemblies by name, and reads what a folder of them offers.</summary>
internal sealed class GameAssemblies
{
    private static readonly string[] Game =
    [
        "LabApi", "Assembly-CSharp", "Assembly-CSharp-firstpass", "Northwood", "NorthwoodLib", "DigitalDust",
        "CommandSystem", "Pooling", "Mirror", "MirrorTurbo", "LiteNetLib4Mirror", "LiteNetLib", "Telepathy",
        "UnityEngine", "Unity",
    ];

    private static readonly string[] System = ["System", "mscorlib", "netstandard", "Microsoft", "WindowsBase"];

    private readonly HashSet<string> _types = new(StringComparer.Ordinal);
    private readonly HashSet<string> _members = new(StringComparer.Ordinal);
    private readonly Dictionary<string, string> _bases = new(StringComparer.Ordinal);

    public static AssemblyKind KindOf(string name)
    {
        bool Is(string known) => name == known || name.StartsWith(known + ".", StringComparison.Ordinal);
        if (Game.Any(Is))
            return AssemblyKind.Game;
        return name == TypeNames.Own || System.Any(Is) ? AssemblyKind.System : AssemblyKind.Library;
    }

    /// <summary>Reads the game assemblies of a folder: the installed server's, or a bridge's.</summary>
    public static GameAssemblies Read(string folder)
    {
        GameAssemblies known = new();
        foreach (string path in Directory.EnumerateFiles(folder, "*.dll"))
        {
            if (KindOf(Path.GetFileNameWithoutExtension(path)) != AssemblyKind.Game)
                continue;
            using FileStream file = File.OpenRead(path);
            using PEReader image = new(file);
            if (image.HasMetadata)
                known.Add(image.GetMetadataReader());
        }
        return known;
    }

    private void Add(MetadataReader reader)
    {
        TypeNames names = new();
        foreach (TypeDefinitionHandle handle in reader.TypeDefinitions)
        {
            TypeDefinition type = reader.GetTypeDefinition(handle);
            string name = TypeNames.FullName(reader, handle);
            _types.Add(name);
            if (!type.BaseType.IsNil && names.Of(reader, type.BaseType) is { } parent)
                _bases[name] = parent.Name;
            foreach (MethodDefinitionHandle method in type.GetMethods())
                _members.Add($"{name}.{reader.GetString(reader.GetMethodDefinition(method).Name)}");
            foreach (FieldDefinitionHandle field in type.GetFields())
                _members.Add($"{name}.{reader.GetString(reader.GetFieldDefinition(field).Name)}");
        }
    }

    /// <summary>Whether it is there by name. Overloads are not told apart.</summary>
    public bool Has(Need need)
    {
        if (need.Member == null)
            return _types.Contains(need.Type);
        string? type = need.Type;
        // A member can be inherited; the end of the chain is .NET's.
        for (int depth = 0; type != null && depth < 64; depth++)
        {
            if (_members.Contains($"{type}.{need.Member}"))
                return true;
            if (!_types.Contains(type))
                return depth > 0 && IsSystemMember(type, need.Member);
            type = _bases.GetValueOrDefault(type);
        }
        return false;
    }

    /// <summary>.NET's own types are not read; only what every object has is known for sure.</summary>
    private static bool IsSystemMember(string type, string member) => type switch
    {
        "System.Object" or "System.ValueType" or "System.Enum" =>
            member is "ToString" or "Equals" or "GetHashCode" or "GetType" or "HasFlag" or "CompareTo",
        _ => type.StartsWith("System.", StringComparison.Ordinal),
    };
}
