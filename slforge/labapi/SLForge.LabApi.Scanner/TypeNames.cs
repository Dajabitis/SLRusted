using System.Collections.Immutable;
using System.Reflection.Metadata;

namespace SLForge.LabApi.Scanner;

/// <summary>A type of another assembly.</summary>
internal readonly record struct TypeName(string Assembly, string Name)
{
    public override string ToString() => Name;
}

/// <summary>Reads types out of signatures and attributes as names, without loading any assembly.</summary>
internal sealed class TypeNames : ISignatureTypeProvider<TypeName, object?>, ICustomAttributeTypeProvider<TypeName>
{
    /// <summary>The assembly name of what the scanned file defines itself.</summary>
    public const string Own = "";

    public static string FullName(MetadataReader reader, TypeDefinitionHandle handle)
    {
        TypeDefinition type = reader.GetTypeDefinition(handle);
        string name = reader.GetString(type.Name);
        TypeDefinitionHandle parent = type.GetDeclaringType();
        if (!parent.IsNil)
            return $"{FullName(reader, parent)}+{name}";
        string space = reader.GetString(type.Namespace);
        return space.Length == 0 ? name : $"{space}.{name}";
    }

    public static TypeName Of(MetadataReader reader, TypeReferenceHandle handle)
    {
        TypeReference type = reader.GetTypeReference(handle);
        string name = reader.GetString(type.Name);
        string space = reader.GetString(type.Namespace);
        string full = space.Length == 0 ? name : $"{space}.{name}";
        switch (type.ResolutionScope.Kind)
        {
            case HandleKind.TypeReference:
                TypeName parent = Of(reader, (TypeReferenceHandle)type.ResolutionScope);
                return new TypeName(parent.Assembly, $"{parent.Name}+{name}");
            case HandleKind.AssemblyReference:
                AssemblyReference assembly = reader.GetAssemblyReference((AssemblyReferenceHandle)type.ResolutionScope);
                return new TypeName(reader.GetString(assembly.Name), full);
            default:
                return new TypeName(Own, full);
        }
    }

    /// <summary>The type a member or base type belongs to, without its generic arguments.</summary>
    public TypeName? Of(MetadataReader reader, EntityHandle handle) => handle.Kind switch
    {
        HandleKind.TypeReference => Of(reader, (TypeReferenceHandle)handle),
        HandleKind.TypeDefinition => new TypeName(Own, FullName(reader, (TypeDefinitionHandle)handle)),
        HandleKind.TypeSpecification =>
            reader.GetTypeSpecification((TypeSpecificationHandle)handle).DecodeSignature(this, null),
        _ => null,
    };

    public TypeName GetTypeFromDefinition(MetadataReader reader, TypeDefinitionHandle handle, byte rawTypeKind) =>
        new(Own, FullName(reader, handle));

    public TypeName GetTypeFromReference(MetadataReader reader, TypeReferenceHandle handle, byte rawTypeKind) =>
        Of(reader, handle);

    public TypeName GetTypeFromSpecification(MetadataReader reader, object? context, TypeSpecificationHandle handle, byte rawTypeKind) =>
        reader.GetTypeSpecification(handle).DecodeSignature(this, context);

    /// <summary><c>Namespace.Type, Assembly, Version=...</c>, as attributes store <c>typeof</c>.</summary>
    public TypeName GetTypeFromSerializedName(string name)
    {
        // The arguments of a generic type have commas of their own.
        int depth = 0, comma = -1;
        for (int i = 0; i < name.Length && comma < 0; i++)
        {
            if (name[i] == '[') depth++;
            else if (name[i] == ']') depth--;
            else if (name[i] == ',' && depth == 0) comma = i;
        }
        if (comma < 0)
            return new TypeName(Own, name);
        string assembly = name[(comma + 1)..].Split(',')[0].Trim();
        return new TypeName(assembly, name[..comma]);
    }

    public TypeName GetPrimitiveType(PrimitiveTypeCode typeCode) => new("mscorlib", $"System.{typeCode}");
    public TypeName GetSystemType() => new("mscorlib", "System.Type");
    public bool IsSystemType(TypeName type) => type.Name == "System.Type";
    // Harmony's enums are all int.
    public PrimitiveTypeCode GetUnderlyingEnumType(TypeName type) => PrimitiveTypeCode.Int32;

    public TypeName GetArrayType(TypeName elementType, ArrayShape shape) => elementType;
    public TypeName GetSZArrayType(TypeName elementType) => elementType;
    public TypeName GetByReferenceType(TypeName elementType) => elementType;
    public TypeName GetPointerType(TypeName elementType) => elementType;
    public TypeName GetPinnedType(TypeName elementType) => elementType;
    public TypeName GetGenericInstantiation(TypeName genericType, ImmutableArray<TypeName> typeArguments) => genericType;
    public TypeName GetModifiedType(TypeName modifier, TypeName unmodifiedType, bool isRequired) => unmodifiedType;
    public TypeName GetFunctionPointerType(MethodSignature<TypeName> signature) => new(Own, "function");
    public TypeName GetGenericMethodParameter(object? genericContext, int index) => new(Own, $"!!{index}");
    public TypeName GetGenericTypeParameter(object? genericContext, int index) => new(Own, $"!{index}");
}
