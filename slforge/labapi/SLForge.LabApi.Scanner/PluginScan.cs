using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;

namespace SLForge.LabApi.Scanner;

/// <summary>A Harmony patch: what it replaces and how.</summary>
internal sealed record Patch(string Where, string Target, IReadOnlyList<string> Kinds, bool SkipsOriginal)
{
    public bool IsTranspiler => Kinds.Contains("Transpiler");
}

/// <summary>Something of the game a plugin uses: a type, or a member of one.</summary>
internal readonly record struct Need(string Assembly, string Type, string? Member) : IComparable<Need>
{
    public int CompareTo(Need other) => string.CompareOrdinal(ToString(), other.ToString());
    public override string ToString() => Member == null ? Type : $"{Type}.{Member}";
}

/// <summary>What one plugin needs, read from its metadata. The plugin is never loaded or run.</summary>
internal sealed class PluginScan
{
    private const string Handlers = "LabApi.Events.Handlers.";
    private const string CustomHandler = "LabApi.Events.CustomHandlers.CustomEventsHandler";
    private static readonly string[] PatchKinds = ["Prefix", "Postfix", "Transpiler", "Finalizer", "ReversePatch"];

    public required string Name { get; init; }
    public SortedSet<Need> Needs { get; } = [];
    /// <summary>LabAPI events, whichever way it listens to them.</summary>
    public SortedSet<string> Events { get; } = new(StringComparer.Ordinal);
    public List<Patch> Patches { get; } = [];
    /// <summary>Patches chosen while running, which a scan cannot list.</summary>
    public bool PatchesByHand { get; private set; }
    public List<string> Commands { get; } = [];
    /// <summary>Unity components of its own, which want <c>Update</c> and collisions.</summary>
    public List<string> Behaviours { get; } = [];
    /// <summary>Assemblies that are neither the game's nor .NET's.</summary>
    public SortedSet<string> Libraries { get; } = new(StringComparer.Ordinal);
    public string? EntryPoint { get; private set; }

    public static PluginScan? Read(string path)
    {
        using FileStream file = File.OpenRead(path);
        using PEReader image = new(file);
        if (!image.HasMetadata)
            return null;
        MetadataReader reader = image.GetMetadataReader();
        PluginScan scan = new() { Name = Path.GetFileNameWithoutExtension(path) };
        scan.Read(reader);
        return scan;
    }

    private void Read(MetadataReader reader)
    {
        TypeNames names = new();
        foreach (AssemblyReferenceHandle handle in reader.AssemblyReferences)
        {
            string name = reader.GetString(reader.GetAssemblyReference(handle).Name);
            if (GameAssemblies.KindOf(name) == AssemblyKind.Library)
                Libraries.Add(name);
        }
        foreach (TypeReferenceHandle handle in reader.TypeReferences)
            Add(TypeNames.Of(reader, handle), null);
        foreach (MemberReferenceHandle handle in reader.MemberReferences)
        {
            MemberReference member = reader.GetMemberReference(handle);
            if (names.Of(reader, member.Parent) is not { } type)
                continue;
            string name = reader.GetString(member.Name);
            Add(type, name);
            if (type.Name.StartsWith(Handlers, StringComparison.Ordinal) && LabApiEvents.FromMember(name) is { } listened)
                Events.Add($"{type.Name[Handlers.Length..]}.{listened}");
            if (type.Name == "HarmonyLib.Harmony" && name == "Patch")
                PatchesByHand = true;
        }
        foreach (TypeDefinitionHandle handle in reader.TypeDefinitions)
            ReadType(reader, names, handle);
        Patches.Sort((a, b) => string.CompareOrdinal(a.Target, b.Target));
        Commands.Sort(StringComparer.Ordinal);
        Behaviours.Sort(StringComparer.Ordinal);
    }

    private void Add(TypeName type, string? member)
    {
        if (GameAssemblies.KindOf(type.Assembly) == AssemblyKind.Game)
            Needs.Add(new Need(type.Assembly, type.Name, member));
    }

    private void ReadType(MetadataReader reader, TypeNames names, TypeDefinitionHandle handle)
    {
        TypeDefinition type = reader.GetTypeDefinition(handle);
        string full = TypeNames.FullName(reader, handle);
        string root = Root(reader, names, handle);
        bool isAbstract = (type.Attributes & TypeAttributes.Abstract) != 0;
        if (root.StartsWith("LabApi.Loader.Features.Plugins.Plugin", StringComparison.Ordinal) && !isAbstract)
            EntryPoint = full;
        if (root is "UnityEngine.MonoBehaviour" or "Mirror.NetworkBehaviour")
            Behaviours.Add(full);
        if (root == CustomHandler)
            ReadOverrides(reader, type);

        List<PatchTarget> onType = PatchTarget.Read(reader, names, type.GetCustomAttributes(), out bool isPatch);
        if (HasAttribute(reader, names, type.GetCustomAttributes(), "CommandSystem.CommandHandlerAttribute"))
            Commands.Add(full);

        List<string> kinds = [];
        bool skips = false;
        bool chosenByCode = false;
        foreach (MethodDefinitionHandle methodHandle in type.GetMethods())
        {
            MethodDefinition method = reader.GetMethodDefinition(methodHandle);
            string name = reader.GetString(method.Name);
            CustomAttributeHandleCollection attributes = method.GetCustomAttributes();
            List<PatchTarget> onMethod = PatchTarget.Read(reader, names, attributes, out bool methodIsPatch);
            string? kind = PatchKinds.FirstOrDefault(k => name == k || HasAttribute(reader, names, attributes, $"HarmonyLib.Harmony{k}"));
            if (name is "TargetMethod" or "TargetMethods")
                chosenByCode = true;
            if (kind == null)
                continue;
            // A prefix that returns bool can keep the original from running.
            bool returnsBool = method.DecodeSignature(names, null).ReturnType.Name == "System.Boolean";
            bool skipsHere = kind == "Prefix" && returnsBool;
            if (methodIsPatch)
            {
                Patches.Add(new Patch($"{full}.{name}", PatchTarget.Describe([.. onType, .. onMethod]), [kind], skipsHere));
                continue;
            }
            kinds.Add(kind);
            skips |= skipsHere;
        }
        if (isPatch && kinds.Count > 0)
            Patches.Add(new Patch(full, chosenByCode ? "(chosen by code)" : PatchTarget.Describe(onType), kinds, skips));
    }

    /// <summary>Events a <c>CustomEventsHandler</c> listens to by overriding their methods.</summary>
    private void ReadOverrides(MetadataReader reader, TypeDefinition type)
    {
        foreach (MethodDefinitionHandle handle in type.GetMethods())
        {
            MethodDefinition method = reader.GetMethodDefinition(handle);
            string name = reader.GetString(method.Name);
            bool overrides = (method.Attributes & (MethodAttributes.Virtual | MethodAttributes.NewSlot)) == MethodAttributes.Virtual;
            if (!overrides || !name.StartsWith("On", StringComparison.Ordinal))
                continue;
            Events.Add(LabApiEvents.FromOverride(name[2..]));
        }
    }

    /// <summary>The first base type that the plugin does not define itself.</summary>
    private static string Root(MetadataReader reader, TypeNames names, TypeDefinitionHandle handle)
    {
        // A malformed file could loop.
        for (int depth = 0; depth < 64; depth++)
        {
            EntityHandle parent = reader.GetTypeDefinition(handle).BaseType;
            if (parent.IsNil)
                return string.Empty;
            if (parent.Kind != HandleKind.TypeDefinition)
                return names.Of(reader, parent)?.Name ?? string.Empty;
            handle = (TypeDefinitionHandle)parent;
        }
        return string.Empty;
    }

    private static bool HasAttribute(MetadataReader reader, TypeNames names, CustomAttributeHandleCollection attributes, string name) =>
        attributes.Any(handle => PatchTarget.TypeOf(reader, names, reader.GetCustomAttribute(handle)) == name);
}

/// <summary>One <c>[HarmonyPatch]</c>. Several on a class and its method add up to a target.</summary>
internal sealed record PatchTarget(string? Type, string? Method, int? MethodType)
{
    private static readonly string[] MethodTypes = ["", " (getter)", " (setter)", " (constructor)", " (static constructor)", " (enumerator)", " (async)"];

    public static string? TypeOf(MetadataReader reader, TypeNames names, CustomAttribute attribute)
    {
        EntityHandle parent = attribute.Constructor.Kind switch
        {
            HandleKind.MemberReference => reader.GetMemberReference((MemberReferenceHandle)attribute.Constructor).Parent,
            HandleKind.MethodDefinition => reader.GetMethodDefinition((MethodDefinitionHandle)attribute.Constructor).GetDeclaringType(),
            _ => default,
        };
        return parent.IsNil ? null : names.Of(reader, parent)?.Name;
    }

    public static List<PatchTarget> Read(MetadataReader reader, TypeNames names, CustomAttributeHandleCollection attributes, out bool any)
    {
        List<PatchTarget> targets = [];
        foreach (CustomAttributeHandle handle in attributes)
        {
            CustomAttribute attribute = reader.GetCustomAttribute(handle);
            if (TypeOf(reader, names, attribute) != "HarmonyLib.HarmonyPatch")
                continue;
            string? type = null, method = null;
            int? methodType = null;
            foreach (CustomAttributeTypedArgument<TypeName> argument in attribute.DecodeValue(names).FixedArguments)
            {
                switch (argument.Value)
                {
                    case TypeName declaring:
                        type ??= declaring.Name;
                        break;
                    // A type given by name comes before its method.
                    case string text when method != null && type == null:
                        (type, method) = (method, text);
                        break;
                    case string text:
                        method = text;
                        break;
                    case int number when argument.Type.Name == "HarmonyLib.MethodType":
                        methodType = number;
                        break;
                }
            }
            targets.Add(new PatchTarget(type, method, methodType));
        }
        any = targets.Count > 0;
        return targets;
    }

    public static string Describe(IReadOnlyList<PatchTarget> parts)
    {
        string type = parts.LastOrDefault(p => p.Type != null)?.Type ?? "?";
        string? method = parts.LastOrDefault(p => p.Method != null)?.Method;
        int methodType = parts.LastOrDefault(p => p.MethodType != null)?.MethodType ?? 0;
        string suffix = methodType >= 0 && methodType < MethodTypes.Length ? MethodTypes[methodType] : string.Empty;
        return method == null ? $"{type}{suffix}" : $"{type}.{method}{suffix}";
    }
}
