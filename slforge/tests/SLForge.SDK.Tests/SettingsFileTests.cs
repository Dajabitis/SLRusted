using System.ComponentModel;
using System.Text.Json.Serialization;
using SLForge.SDK.Plugin;

internal static unsafe partial class Program
{
    sealed class Role
    {
        [Description("Its name")]
        public string Name { get; set; } = "";
    }

    sealed class Settings
    {
        [Description("This is a comment\nin two lines")]
        public int Test { get; set; } = 123;
        public string Text { get; set; } = "Połączono \"z\" // {0}";
        [Description("Renamed"), JsonPropertyName("other")]
        public int? Number { get; set; }
        public List<Role> Roles { get; set; } = [new() { Name = "vip" }];
        public Dictionary<string, Role> ByName { get; set; } = new() { ["Test"] = new() };
        public List<int> Empty { get; set; } = [];
    }

    const string WrittenSettings = """
        {
          // This is a comment
          // in two lines
          "Test": 123,
          "Text": "Połączono \"z\" // {0}",
          // Renamed
          "other": null,
          "Roles": [
            {
              // Its name
              "Name": "vip"
            }
          ],
          "ByName": {
            "Test": {
              // Its name
              "Name": ""
            }
          },
          "Empty": []
        }

        """;

    static void PathsTests()
    {
        Expect<InvalidOperationException>(() => _ = Paths.SLForge);
        string root = Path.Combine(Path.GetTempPath(), "SLForge");
        string configs = Path.Combine(root, "configs", "7777"), data = Path.Combine(root, "data", "7777");
        Paths.Use(Path.Combine(root, "plugins"), configs, data);
        Check(Paths.SLForge == root && Paths.Plugins == Path.Combine(root, "plugins"), "SLForge's folder is the one above");
        Check(Paths.Configs == configs && Paths.Data == data, "the folders of this port");
    }

    static void SettingsFileTests()
    {
        string directory = Path.Combine(Path.GetTempPath(), $"slforge-settings-{Guid.NewGuid():N}");
        string file = Path.Combine(directory, "settings.jsonc"), old = Path.Combine(directory, "settings.json");
        string kept = Path.Combine(directory, "settings.json.old");
        try
        {
            Settings loaded = SettingsFile.LoadOrCreate(directory, new Settings());
            Check(File.ReadAllText(file) == WrittenSettings, "descriptions become comments");
            Check(loaded.Text == new Settings().Text && loaded.Roles[0].Name == "vip" && !File.Exists(kept), "what is written can be read");

            File.WriteAllText(file, "{ /* mine */ \"Test\": 5, // five\n }");
            loaded = SettingsFile.LoadOrCreate(directory, new Settings());
            Check(loaded.Test == 5 && loaded.Text == new Settings().Text, "comments and a last comma are fine, and what is missing keeps its default");

            File.Delete(file);
            File.WriteAllText(old, "{ broken");
            Expect<System.Text.Json.JsonException>(() => SettingsFile.LoadOrCreate(directory, new Settings()));
            Check(File.ReadAllText(old) == "{ broken" && !File.Exists(file), "older settings that cannot be read stay as they are");
            const string Older = "{\"Test\": 7}";
            File.WriteAllText(old, Older);
            loaded = SettingsFile.LoadOrCreate(directory, new Settings());
            Check(loaded.Test == 7 && File.ReadAllText(file).Contains("// This is a comment"), "older settings are taken over");
            Check(!File.Exists(old) && File.ReadAllText(kept) == Older, "the older file is kept");
            File.WriteAllText(old, "{\"Test\": 8}");
            Check(SettingsFile.LoadOrCreate(directory, new Settings()).Test == 7 && File.Exists(old), "the new file counts once it is there");
            Check(Directory.GetFiles(directory, "*.tmp").Length == 0, "no temporary file is left");
        }
        finally { Directory.Delete(directory, true); }
    }
}
