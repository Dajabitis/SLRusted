using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.Json.Serialization.Metadata;

namespace SLForge.SDK.Plugin;

/// <summary>The settings of a plugin in YAML. <see cref="SettingsYaml"/> only knows the text; what belongs where in a
/// class is up to <see cref="JsonSerializer"/>.</summary>
internal static class SettingsFile
{
    internal const string Name = "settings.yml";
    /// <summary>Where the settings were before.</summary>
    private const string OldName = "settings.json";

    /// <summary>New for each use, as they remember the types they have seen, which would keep an unloaded plugin
    /// in memory.</summary>
    private static JsonSerializerOptions Options() => new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        NumberHandling = JsonNumberHandling.AllowReadingFromString,
        Converters = { new JsonStringEnumConverter() },
        TypeInfoResolver = new DefaultJsonTypeInfoResolver(),
    };

    /// <summary>The older file has the names of the class.</summary>
    private static JsonSerializerOptions OldOptions() => new()
    {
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
        T settings = JsonSerializer.Deserialize<T>(File.ReadAllText(old), OldOptions())
            ?? throw new InvalidDataException($"Invalid plugin settings: {old}");
        Write(directory, settings);
        File.Move(old, $"{old}.old", overwrite: true);
        return settings;
    }

    private static T Read<T>(string file) where T : class
    {
        try { return SettingsYaml.Read<T>(File.ReadAllText(file), Options()); }
        catch (FormatException error) { throw new InvalidDataException($"{file}, {error.Message}", error); }
    }

    internal static void Write<T>(string directory, T value) where T : class
    {
        Directory.CreateDirectory(directory);
        string temporary = Path.Combine(directory, $".settings-{Guid.NewGuid():N}.tmp");
        try
        {
            File.WriteAllText(temporary, SettingsYaml.Text(value, Options()));
            File.Move(temporary, Path.Combine(directory, Name), overwrite: true);
        }
        finally { File.Delete(temporary); }
    }
}
