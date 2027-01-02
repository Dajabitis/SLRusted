using System.ComponentModel;
using System.Reflection;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization.Metadata;

namespace SLForge.SDK.Plugin;

/// <summary>The settings of a plugin: JSON with each <see cref="DescriptionAttribute"/> as a comment.</summary>
internal static class SettingsFile
{
    internal const string Name = "settings.jsonc";
    /// <summary>Before comments the settings were here.</summary>
    private const string OldName = "settings.json";
    private const string KeptName = OldName + ".old";
    private const string Indent = "  ";

    /// <summary>New for each use, as they remember the types they have seen, which would keep an unloaded plugin
    /// in memory.</summary>
    private static JsonSerializerOptions Options() => new()
    {
        ReadCommentHandling = JsonCommentHandling.Skip,
        AllowTrailingCommas = true,
        WriteIndented = true,
        // People read this file, so letters stay letters.
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        TypeInfoResolver = new DefaultJsonTypeInfoResolver(),
    };

    internal static T LoadOrCreate<T>(string directory, T defaults) where T : class
    {
        string file = Path.Combine(directory, Name), old = Path.Combine(directory, OldName);
        if (File.Exists(file))
            return Read<T>(file);
        if (!File.Exists(old))
        {
            Write(directory, defaults);
            return Read<T>(file);
        }
        // One that cannot be read stays where it is, for its owner to correct.
        T settings = Read<T>(old);
        Write(directory, settings);
        File.Move(old, Path.Combine(directory, KeptName), overwrite: true);
        return settings;
    }

    private static T Read<T>(string file) => JsonSerializer.Deserialize<T>(File.ReadAllText(file), Options())
        ?? throw new InvalidDataException($"Invalid plugin settings: {file}");

    internal static void Write<T>(string directory, T value) where T : class
    {
        Directory.CreateDirectory(directory);
        string temporary = Path.Combine(directory, $".settings-{Guid.NewGuid():N}.tmp");
        try
        {
            File.WriteAllText(temporary, Text(value));
            File.Move(temporary, Path.Combine(directory, Name), overwrite: true);
        }
        finally { File.Delete(temporary); }
    }

    private static string Text(object value)
    {
        JsonSerializerOptions options = Options();
        StringBuilder text = new();
        Write(text, JsonSerializer.SerializeToElement(value, value.GetType(), options), value.GetType(), options, "");
        return text.Append('\n').ToString();
    }

    /// <param name="type">Null for what only the serializer knows.</param>
    private static void Write(StringBuilder text, JsonElement element, Type? type, JsonSerializerOptions options, string indent)
    {
        JsonTypeInfo? known = type is null ? null : options.GetTypeInfo(Nullable.GetUnderlyingType(type) ?? type);
        string inner = indent + Indent, separator = "\n";
        switch (element.ValueKind)
        {
            case JsonValueKind.Object when element.EnumerateObject().Any():
                text.Append('{');
                foreach (JsonProperty property in element.EnumerateObject())
                {
                    JsonPropertyInfo? about = known is { Kind: JsonTypeInfoKind.Object }
                        ? known.Properties.FirstOrDefault(candidate => candidate.Name == property.Name) : null;
                    text.Append(separator);
                    if (about?.AttributeProvider?.GetCustomAttributes(typeof(DescriptionAttribute), true) is [DescriptionAttribute description, ..])
                        foreach (string line in description.Description.ReplaceLineEndings("\n").Split('\n'))
                            text.Append(inner).Append("// ").Append(line).Append('\n');
                    text.Append(inner).Append(JsonSerializer.Serialize(property.Name, options)).Append(": ");
                    Write(text, property.Value, about?.PropertyType ?? known?.ElementType, options, inner);
                    separator = ",\n";
                }
                text.Append('\n').Append(indent).Append('}');
                break;
            case JsonValueKind.Array when element.GetArrayLength() > 0:
                text.Append('[');
                foreach (JsonElement item in element.EnumerateArray())
                {
                    text.Append(separator).Append(inner);
                    Write(text, item, known?.ElementType, options, inner);
                    separator = ",\n";
                }
                text.Append('\n').Append(indent).Append(']');
                break;
            default:
                text.Append(element.GetRawText());
                break;
        }
    }
}
