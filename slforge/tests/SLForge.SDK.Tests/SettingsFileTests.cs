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
        public DayOfWeek Day { get; set; } = DayOfWeek.Monday;
        public List<string> Odd { get; set; } = ["5", "yes", "it's: #1", "two\nlines", "😀 a", " b "];
    }

    const string WrittenSettings = """
        # This is a comment
        # in two lines
        test: 123
        text: Połączono "z" // {0}
        # Renamed
        other: null
        roles:
          - # Its name
            name: vip
        by_name:
          Test:
            # Its name
            name: ''
        empty: []
        day: Monday
        odd:
          - '5'
          - 'yes'
          - "it's: #1"
          - |-
            two
            lines
          - "\U0001F600 a"
          - ' b '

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
        string file = Path.Combine(directory, "settings.yml");
        string json = Path.Combine(directory, "settings.json");
        Settings Load() => SettingsFile.LoadOrCreate(directory, new Settings());
        Settings From(string yaml)
        {
            File.WriteAllText(file, yaml);
            return Load();
        }
        void Refused(string yaml, string why)
        {
            try { From(yaml); }
            catch (InvalidDataException error)
            {
                Check(error.Message.Contains(why) && File.ReadAllText(file) == yaml, $"says \"{why}\", not \"{error.Message}\"");
                return;
            }
            Check(false, $"refuses what has to say \"{why}\"");
        }
        try
        {
            Settings loaded = Load();
            Check(File.ReadAllText(file) == WrittenSettings, $"descriptions become comments:\n{File.ReadAllText(file)}");
            Check(loaded.Text == new Settings().Text && loaded.Roles[0].Name == "vip" && loaded.ByName["Test"].Name == ""
                && loaded.Number is null && loaded.Day == DayOfWeek.Monday && loaded.Odd.SequenceEqual(new Settings().Odd), "what is written can be read");
            SettingsFile.Write(directory, loaded);
            Check(File.ReadAllText(file) == WrittenSettings, "and is written the same again");

            loaded.Odd = [" a\nb", "a \n b", "a\n", "a\n\n", "\n", "a\r\nb", "a\tb", "# a", "a # b", "a: b", "- a", "[a]", "{0}", "@a", "%a", "*a", "&a", "!a",
                "|", ">", "`a`", "'", "\"", "\\", "1e3", ".5", "+1", "0x1F", "1,5", "NaN", "Null", "ON", "---", "...", "?", ",", "\u2028", "\u0001", "2027-01-02"];
            SettingsFile.Write(directory, loaded);
            List<string> read = Load().Odd;
            Check(read.SequenceEqual(loaded.Odd), $"any text comes back: {string.Join(" | ", loaded.Odd.Zip(read).Where(one => one.First != one.Second))}");

            loaded = From("# mine\ntest: 5 # five\ntext: 007\nother: +08\nday: 2\nroles: [{name: a}, {name: b}]\n");
            Check(loaded is { Test: 5, Text: "007", Number: 8, Day: DayOfWeek.Tuesday } && loaded.Roles[1].Name == "b", "text and numbers go by the class");
            Check(loaded.Odd.Count == new Settings().Odd.Count, "what is missing keeps its default");
            Check(From("# nothing\n").Test == 123 && From("text:\n").Text == "", "an empty file, and an empty text");

            Refused("day: Monday\ntest: many\n", "line 2: 'many' does not fit test");
            Refused("test: 1,5\n", "line 1: '1,5' does not fit test");
            Refused("roles:\n  - name: a\n    name: b\n", "line 3: name is there twice");
            Refused("test: 1\n  text: a\n", "line 2: ");
            Refused("text: &a b\nodd: [*a]\n", "line 2: aliases");
            Refused("odd: " + new string('[', 100) + new string(']', 100), "line 1: this is too deep");

            File.Delete(file);
            File.WriteAllText(json, "{ broken");
            Expect<System.Text.Json.JsonException>(() => Load());
            Check(File.ReadAllText(json) == "{ broken" && !File.Exists(file), "older settings that cannot be read stay as they are");
            const string Older = "{ \"Test\": 7, \"Day\": 3, \"ByName\": { \"A\": { \"Name\": \"b\" } } }";
            File.WriteAllText(json, Older);
            loaded = Load();
            Check(loaded is { Test: 7, Day: DayOfWeek.Wednesday } && loaded.ByName["A"].Name == "b" && Load().Test == 7
                && File.ReadAllText(file).StartsWith("# This is a comment"), "older settings are taken over");
            Check(!File.Exists(json) && File.ReadAllText($"{json}.old") == Older, "the older file is kept");
            File.WriteAllText(json, "{\"Test\": 8}");
            Check(Load().Test == 7 && File.Exists(json), "the new file counts once it is there");
            Check(Directory.GetFiles(directory, "*.tmp").Length == 0, "no temporary file is left");
        }
        finally { Directory.Delete(directory, true); }
    }
}
