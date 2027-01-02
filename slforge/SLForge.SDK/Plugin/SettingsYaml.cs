using System.ComponentModel;
using System.Globalization;
using System.Text.Json;
using System.Text.Json.Serialization.Metadata;
using YamlDotNet.Core;
using YamlDotNet.Core.Events;

namespace SLForge.SDK.Plugin;

/// <summary>Turns YAML into what the serializer reads, and back with each <see cref="DescriptionAttribute"/> as a comment.</summary>
internal static class SettingsYaml
{
    /// <summary>As deep as the serializer goes.</summary>
    private const int Deepest = 64;

    /// <summary>What YAML, also in older versions, takes for something else than text.</summary>
    private static readonly HashSet<string> Words = new(StringComparer.OrdinalIgnoreCase)
        { "", "~", "null", "true", "false", "yes", "no", "on", "off", "y", "n" };

    private static JsonTypeInfo? About(Type? type, JsonSerializerOptions options) =>
        type is null ? null : options.GetTypeInfo(Nullable.GetUnderlyingType(type) ?? type);

    private static JsonPropertyInfo? Property(JsonTypeInfo? about, string name) =>
        about is { Kind: JsonTypeInfoKind.Object } ? about.Properties.FirstOrDefault(one => one.Name == name) : null;

    // Writing.

    internal static string Text(object value, JsonSerializerOptions options)
    {
        using StringWriter text = new() { NewLine = "\n" };
        Emitter yaml = new(text, EmitterSettings.Default.WithIndentedSequences());
        yaml.Emit(new StreamStart());
        yaml.Emit(new DocumentStart(null, null, isImplicit: true));
        Write(yaml, JsonSerializer.SerializeToElement(value, value.GetType(), options), About(value.GetType(), options), options);
        yaml.Emit(new DocumentEnd(isImplicit: true));
        yaml.Emit(new StreamEnd());
        return text.ToString();
    }

    private static void Write(Emitter yaml, JsonElement element, JsonTypeInfo? about, JsonSerializerOptions options)
    {
        switch (element.ValueKind)
        {
            case JsonValueKind.Object:
                yaml.Emit(new MappingStart());
                foreach (JsonProperty property in element.EnumerateObject())
                {
                    JsonPropertyInfo? known = Property(about, property.Name);
                    WriteComment(yaml, known);
                    WriteText(yaml, property.Name);
                    Write(yaml, property.Value, About(known?.PropertyType ?? about?.ElementType, options), options);
                }
                yaml.Emit(new MappingEnd());
                break;
            case JsonValueKind.Array:
                yaml.Emit(new SequenceStart(null, null, isImplicit: true, element.GetArrayLength() == 0 ? SequenceStyle.Flow : SequenceStyle.Block));
                foreach (JsonElement item in element.EnumerateArray())
                    Write(yaml, item, About(about?.ElementType, options), options);
                yaml.Emit(new SequenceEnd());
                break;
            case JsonValueKind.String:
                WriteText(yaml, element.GetString()!);
                break;
            default:
                yaml.Emit(new Scalar(element.GetRawText()));
                break;
        }
    }

    private static void WriteComment(Emitter yaml, JsonPropertyInfo? about)
    {
        if (about?.AttributeProvider?.GetCustomAttributes(typeof(DescriptionAttribute), true) is [DescriptionAttribute description, ..])
            foreach (string line in description.Description.ReplaceLineEndings("\n").Split('\n'))
                yaml.Emit(new Comment(line, isInline: false));
    }

    /// <summary>In quotes where it would be read as something else. The emitter adds those that the text itself needs.</summary>
    private static void WriteText(Emitter yaml, string text)
    {
        bool isMistakable = Words.Contains(text) || char.IsDigit(text[0]) || text[0] is '+' or '-' or '.';
        ScalarStyle style = isMistakable ? ScalarStyle.SingleQuoted
            // A block of lines would lose it.
            : text.Contains('\r') ? ScalarStyle.DoubleQuoted
            : text.Contains('\n') ? ScalarStyle.Literal
            : ScalarStyle.Any;
        yaml.Emit(new Scalar(null, null, text, style, true, true));
    }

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
        else if (long.TryParse(text, CultureInfo.InvariantCulture, out long whole))
            writer.WriteNumberValue(whole);
        else if (ulong.TryParse(text, CultureInfo.InvariantCulture, out ulong large))
            writer.WriteNumberValue(large);
        else if (double.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture, out double number) && double.IsFinite(number))
            writer.WriteNumberValue(number);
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
