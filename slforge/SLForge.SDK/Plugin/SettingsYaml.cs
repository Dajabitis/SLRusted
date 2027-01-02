using System.ComponentModel;
using System.Globalization;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization.Metadata;
using System.Text.RegularExpressions;
using YamlDotNet.Core;
using YamlDotNet.Core.Events;

namespace SLForge.SDK.Plugin;

/// <summary>Turns YAML into what the serializer reads, and back with each <see cref="DescriptionAttribute"/> as a comment.</summary>
internal static partial class SettingsYaml
{
    private const string Indent = "  ";
    /// <summary>As deep as the serializer goes.</summary>
    private const int Deepest = 64;

    /// <summary>Text that means the same with and without quotes.</summary>
    [GeneratedRegex(@"^[\p{L}_](?:[\p{L}\p{N}_./-]|[ ](?=[\p{L}\p{N}_./-]))*\z")]
    private static partial Regex Plain();
    /// <summary>What readers of YAML, also older ones, take for something else than text.</summary>
    [GeneratedRegex(@"^(?:null|true|false|yes|no|on|off|y|n)\z", RegexOptions.IgnoreCase)]
    private static partial Regex Word();
    [GeneratedRegex(@"^(?<sign>[-+]?)(?<whole>[0-9]*)(?:\.(?<part>[0-9]*))?(?<power>[eE][-+]?[0-9]+)?\z")]
    private static partial Regex Number();

    private static JsonTypeInfo? About(Type? type, JsonSerializerOptions options) =>
        type is null ? null : options.GetTypeInfo(Nullable.GetUnderlyingType(type) ?? type);

    private static JsonPropertyInfo? Property(JsonTypeInfo? about, string name) =>
        about is { Kind: JsonTypeInfoKind.Object } ? about.Properties.FirstOrDefault(one => one.Name == name) : null;

    // Writing.

    internal static string Text(object value, JsonSerializerOptions options)
    {
        StringBuilder text = new();
        JsonElement whole = JsonSerializer.SerializeToElement(value, value.GetType(), options);
        WriteLines(text, whole, About(value.GetType(), options), options, "");
        return text.ToString();
    }

    /// <summary>A mapping or a list with each entry on lines of its own.</summary>
    /// <param name="first">What stands before the first entry, after its comment, instead of the indent.</param>
    private static void WriteLines(StringBuilder text, JsonElement element, JsonTypeInfo? about, JsonSerializerOptions options,
        string indent, string? first = null)
    {
        if (!HasLines(element))
        {
            text.Append(first ?? indent).Append(Scalar(element, options)).Append('\n');
            return;
        }
        if (element.ValueKind == JsonValueKind.Array)
        {
            foreach (JsonElement item in element.EnumerateArray())
            {
                WriteLines(text, item, About(about?.ElementType, options), options, indent + Indent, $"{first ?? indent}- ");
                first = null;
            }
            return;
        }
        foreach (JsonProperty property in element.EnumerateObject())
        {
            JsonPropertyInfo? known = Property(about, property.Name);
            if (known?.AttributeProvider?.GetCustomAttributes(typeof(DescriptionAttribute), true) is [DescriptionAttribute description, ..])
                foreach (string line in description.Description.ReplaceLineEndings("\n").Split('\n'))
                    // Above the dash of a list, which is as far in as the dash.
                    text.Append(first is null ? indent : indent[..^Indent.Length]).Append($"# {line}".TrimEnd()).Append('\n');
            text.Append(first ?? indent).Append(Quoted(property.Name, options)).Append(':');
            first = null;
            if (HasLines(property.Value))
            {
                text.Append('\n');
                WriteLines(text, property.Value, About(known?.PropertyType ?? about?.ElementType, options), options, indent + Indent);
            }
            else
                text.Append(' ').Append(Scalar(property.Value, options)).Append('\n');
        }
    }

    private static bool HasLines(JsonElement element) => element.ValueKind switch
    {
        JsonValueKind.Object => element.EnumerateObject().Any(),
        JsonValueKind.Array => element.GetArrayLength() > 0,
        _ => false,
    };

    private static string Scalar(JsonElement element, JsonSerializerOptions options) =>
        element.ValueKind == JsonValueKind.String ? Quoted(element.GetString()!, options) : element.GetRawText();

    private static string Quoted(string text, JsonSerializerOptions options) =>
        Plain().IsMatch(text) && !Word().IsMatch(text) ? text
            // In double quotes YAML knows all that JSON does.
            : text.Any(char.IsControl) || text.Contains('\u2028') || text.Contains('\u2029') ? JsonSerializer.Serialize(text, options)
            : $"'{text.Replace("'", "''")}'";

    // Reading.

    /// <exception cref="FormatException">With the line.</exception>
    internal static T Read<T>(string text, JsonSerializerOptions options) where T : class
    {
        Dictionary<string, Scalar> scalars = [];
        using MemoryStream json = new();
        try
        {
            Parser parser = new(new StringReader(text));
            parser.Consume<StreamStart>();
            using Utf8JsonWriter writer = new(json);
            if (parser.TryConsume<DocumentStart>(out _) && !IsNothing(parser))
            {
                Copy(parser, writer, About(typeof(T), options), false, options, "$", 0, scalars);
                parser.Consume<DocumentEnd>();
                if (parser.Accept<DocumentStart>(out DocumentStart? second))
                    throw At(second.Start, "a second document begins here");
            }
            else
            {
                // Nothing but comments: everything is as the plugin has it.
                writer.WriteStartObject();
                writer.WriteEndObject();
            }
        }
        catch (YamlException error) { throw At(error.Start, Lower(error.Message), error); }

        try
        {
            return JsonSerializer.Deserialize<T>(json.ToArray(), options) ?? throw new FormatException("the settings are empty");
        }
        catch (JsonException error)
        {
            throw error.Path is { } path && scalars.TryGetValue(path, out Scalar? wrong)
                ? At(wrong.Start, $"'{wrong.Value}' does not fit {path.TrimStart('$', '.')}", error)
                : new FormatException(Lower(error.Message), error);
        }
    }

    private static FormatException At(Mark at, string what, Exception? inner = null) => new($"line {at.Line}: {what}", inner);
    private static string Lower(string text) => text.Length == 0 ? text : char.ToLowerInvariant(text[0]) + text[1..];

    private static bool IsNothing(Parser parser) =>
        parser.Accept<Scalar>(out Scalar? scalar) && scalar is { Style: ScalarStyle.Plain, Value.Length: 0 };

    private static void Copy(Parser parser, Utf8JsonWriter writer, JsonTypeInfo? about, bool isConverted, JsonSerializerOptions options,
        string path, int depth, Dictionary<string, Scalar> scalars)
    {
        ParsingEvent next = parser.Current!;
        if (depth > Deepest)
            throw At(next.Start, "this is too deep");
        if (parser.TryConsume<Scalar>(out Scalar? scalar))
        {
            scalars[path] = scalar;
            Copy(scalar, writer, isConverted ? null : about);
        }
        else if (parser.TryConsume<SequenceStart>(out _))
        {
            writer.WriteStartArray();
            for (int i = 0; !parser.TryConsume<SequenceEnd>(out _); i++)
                Copy(parser, writer, About(about?.ElementType, options), false, options, $"{path}[{i}]", depth + 1, scalars);
            writer.WriteEndArray();
        }
        else if (parser.TryConsume<MappingStart>(out _))
        {
            HashSet<string> names = [];
            writer.WriteStartObject();
            while (!parser.TryConsume<MappingEnd>(out _))
            {
                if (!parser.TryConsume<Scalar>(out Scalar? key))
                    throw At(parser.Current!.Start, "a name is missing");
                if (!names.Add(key.Value))
                    throw At(key.Start, $"{key.Value} is there twice");
                writer.WritePropertyName(key.Value);
                JsonPropertyInfo? known = Property(about, key.Value);
                Copy(parser, writer, About(known?.PropertyType ?? about?.ElementType, options), known?.CustomConverter is not null, options,
                    path + Step(key.Value), depth + 1, scalars);
            }
            writer.WriteEndObject();
        }
        else
            // An alias, with which a small file could grow without end.
            throw At(next.Start, "aliases such as *name cannot be used here");
    }

    /// <summary>As <see cref="JsonException.Path"/> has it.</summary>
    private static string Step(string name) =>
        name.AsSpan().IndexOfAny(" .'/\"[]()\t\n\r\f\b\\\u0085\u2028\u2029") < 0 ? $".{name}" : $"['{name}']";

    private static void Copy(Scalar scalar, Utf8JsonWriter writer, JsonTypeInfo? about)
    {
        string text = scalar.Value;
        bool isText = TakesText(about);
        if (scalar.Style != ScalarStyle.Plain || (isText && text.Length == 0 && about!.Type == typeof(string)))
            writer.WriteStringValue(text);
        else if (text is "" or "~" or "null" or "Null" or "NULL")
            writer.WriteNullValue();
        else if (isText)
            writer.WriteStringValue(text);
        else if (text is "true" or "True" or "TRUE" or "false" or "False" or "FALSE")
            writer.WriteBooleanValue(text[0] is 't' or 'T');
        else if (Number().Match(text) is { Success: true } number && (number.Groups["whole"].Length > 0 || number.Groups["part"].Length > 0))
        {
            string whole = number.Groups["whole"].Value.TrimStart('0'), part = number.Groups["part"].Value;
            writer.WriteRawValue(string.Create(CultureInfo.InvariantCulture,
                $"{(number.Groups["sign"].Value == "-" ? "-" : "")}{(whole.Length > 0 ? whole : "0")}{(part.Length > 0 ? $".{part}" : "")}{number.Groups["power"].Value}"));
        }
        else
            writer.WriteStringValue(text);
    }

    /// <summary>Whether a value without quotes is text, also when it looks like a number: a name, a time, a version.</summary>
    private static bool TakesText(JsonTypeInfo? about) =>
        about is { Kind: JsonTypeInfoKind.None } && about.Converter.GetType().Assembly == typeof(JsonSerializer).Assembly
        && (about.Type == typeof(char) || !(about.Type.IsPrimitive || about.Type.IsEnum || about.Type == typeof(decimal)
            || about.Type == typeof(Int128) || about.Type == typeof(UInt128) || about.Type == typeof(Half) || about.Type == typeof(object)
            || about.Type == typeof(JsonElement) || about.Type == typeof(JsonDocument)
            || typeof(System.Text.Json.Nodes.JsonNode).IsAssignableFrom(about.Type)));
}
