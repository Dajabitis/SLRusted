using System.Text.Json;

namespace SLForge.SDK.Plugin;

/// <summary>What one Remote Admin group may do in plugins.</summary>
public sealed class PermissionGroup
{
    /// <summary>Groups whose permissions this one has too.</summary>
    public IReadOnlyList<string> InheritedGroups { get; init; } = [];
    /// <summary>Permissions such as "myplugin.heal". "myplugin.*" stands for the level below "myplugin",
    /// "myplugin.*.*" for up to two levels, "myplugin.^*" for all levels, and ".*" for every permission.
    /// A "-" in front takes them away, also from what is inherited: ".*" with "-myplugin.heal" is everything but that.</summary>
    public IReadOnlyList<string> Permissions { get; init; } = [];
}

/// <summary>
/// Permissions that plugins make up themselves, given to the groups of <c>config_remoteadmin.txt</c> in
/// <c>SLForge/configs/permissions.json</c>. All ports share the file, and LabAPI plugins ask it too. Players without a
/// group have those of "default". The rules are LabAPI's, with more
/// than one level and "-" to refuse. An edited file counts within a second.
/// </summary>
public static class PluginPermissions
{
    internal const string FileName = "permissions.json";
    /// <summary>The group of players who have none.</summary>
    public const string DefaultGroup = "default";
    private const string OneLevel = ".*";
    private const string AllLevels = ".^*";
    private const char Refused = '-';
    private const long LookEveryMilliseconds = 1000;

    private static readonly JsonSerializerOptions Format = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
        PropertyNameCaseInsensitive = true,
        ReadCommentHandling = JsonCommentHandling.Skip,
        AllowTrailingCommas = true,
        WriteIndented = true,
        Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
    };

    private static readonly Lock Gate = new();
    private static Dictionary<string, PermissionGroup> groups = [];
    private static string? file;
    private static DateTime written;
    private static long looked;
    /// <summary>The file could not be read, so it must not be written over.</summary>
    private static bool unreadable;

    /// <summary>The host names the file once; it is created if there is none.</summary>
    internal static void Use(string path)
    {
        lock (Gate)
        {
            if (file == path) return;
            (file, groups, unreadable) = (path, [], false);
            if (File.Exists(path))
            {
                Read();
                return;
            }
            try { Save(new() { [DefaultGroup] = new() }); }
            catch (Exception error) when (error is IOException or UnauthorizedAccessException)
            {
                Log.Error($"{path} could not be created: {error.Message}");
            }
        }
    }

    /// <summary>The groups as they are now.</summary>
    public static IReadOnlyDictionary<string, PermissionGroup> Groups
    {
        get
        {
            lock (Gate)
            {
                Look();
                return groups;
            }
        }
    }

    /// <param name="group">Null for a player without a group.</param>
    public static bool Has(string? group, string permission)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(permission);
        return IsGiven(Written(group), permission);
    }

    /// <summary>What the group has, inherited permissions included. One like "myplugin.*" is told as written, even
    /// when something below it is refused, so ask <see cref="Has"/> about a single permission.</summary>
    public static IReadOnlyList<string> Of(string? group)
    {
        var written = Written(group);
        return [.. written.Where(entry => entry[0] != Refused && IsGiven(written, entry)).Distinct(StringComparer.Ordinal)];
    }

    /// <summary>A refusal counts wherever it stands.</summary>
    private static bool IsGiven(List<string> written, string permission)
    {
        return written.Any(entry => Covers(entry, permission))
            && !written.Any(entry => entry[0] == Refused && Covers(entry.AsSpan(1), permission));
    }

    private static bool Covers(ReadOnlySpan<char> entry, ReadOnlySpan<char> permission)
    {
        if (entry.SequenceEqual(permission)) return true;
        int levels = 0;
        if (entry.EndsWith(AllLevels))
        {
            entry = entry[..^AllLevels.Length];
            levels = int.MaxValue;
        }
        for (; levels != int.MaxValue && entry.EndsWith(OneLevel); levels++) entry = entry[..^OneLevel.Length];
        if (levels == 0) return false;
        // Nothing in front, as in ".*".
        if (entry.IsEmpty) return true;
        if (!permission.StartsWith(entry) || permission.Length <= entry.Length + 1 || permission[entry.Length] != '.') return false;
        var below = permission[entry.Length..];
        // Of() asks about entries too, and one for all levels is more than any number of stars.
        return levels == int.MaxValue || !below.EndsWith(AllLevels) && below.Count('.') <= levels;
    }

    private static List<string> Written(string? group) => [.. Inherited(group).SelectMany(one => one.Permissions)];

    /// <summary>Gives permissions to a group, or refuses them with a "-" in front, and saves the file.</summary>
    /// <returns>False when the file could not be read or written.</returns>
    public static bool Add(string? group, params string[] permissions) =>
        Change(group, old => [.. old.Except(permissions.Select(Opposite), StringComparer.Ordinal).Union(permissions, StringComparer.Ordinal)]);

    private static string Opposite(string permission) =>
        permission.StartsWith(Refused) ? permission[1..] : Refused + permission;

    /// <summary>Takes permissions from a group and saves the file. Inherited ones stay.</summary>
    /// <returns>False when the file could not be read or written.</returns>
    public static bool Remove(string? group, params string[] permissions) =>
        Change(group, old => [.. old.Except(permissions, StringComparer.Ordinal)]);

    /// <summary>Replaces or adds whole groups and saves the file.</summary>
    /// <returns>False when the file could not be read or written.</returns>
    public static bool SetGroups(IEnumerable<KeyValuePair<string, PermissionGroup>> changed)
    {
        ArgumentNullException.ThrowIfNull(changed);
        lock (Gate)
        {
            Look();
            var next = new Dictionary<string, PermissionGroup>(groups);
            foreach (var (name, group) in changed) next[name] = Clean(group);
            return TrySave(next);
        }
    }

    /// <summary>Reads the file again right away.</summary>
    public static void Reload()
    {
        lock (Gate)
            if (file is not null) Read();
    }

    private static bool Change(string? group, Func<IReadOnlyList<string>, IReadOnlyList<string>> change)
    {
        lock (Gate)
        {
            Look();
            string name = group ?? DefaultGroup;
            var old = groups.GetValueOrDefault(name) ?? new();
            return TrySave(new(groups)
            {
                [name] = new() { InheritedGroups = old.InheritedGroups, Permissions = change(old.Permissions) },
            });
        }
    }

    private static List<PermissionGroup> Inherited(string? group)
    {
        var all = Groups;
        List<PermissionGroup> found = [];
        HashSet<string> seen = [];
        Queue<string> open = new([group ?? DefaultGroup]);
        while (open.TryDequeue(out var name))
        {
            // Groups may inherit from each other in a circle.
            if (!seen.Add(name) || !all.TryGetValue(name, out var one)) continue;
            found.Add(one);
            foreach (string next in one.InheritedGroups) open.Enqueue(next);
        }
        return found;
    }

    private static void Look()
    {
        if (file is null || System.Environment.TickCount64 - looked < LookEveryMilliseconds) return;
        looked = System.Environment.TickCount64;
        // An editor may take the file away for a moment while it saves.
        if (File.Exists(file) && File.GetLastWriteTimeUtc(file) != written) Read();
    }

    private static void Read()
    {
        looked = System.Environment.TickCount64;
        try
        {
            written = File.GetLastWriteTimeUtc(file!);
            var read = JsonSerializer.Deserialize<Dictionary<string, PermissionGroup?>>(File.ReadAllText(file!), Format)
                ?? throw new JsonException("the file is empty");
            groups = read.ToDictionary(pair => pair.Key, pair => Clean(pair.Value));
            unreadable = false;
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or JsonException)
        {
            unreadable = true;
            Log.Error($"{file} could not be read, so the permissions stay as they were: {error.Message}");
        }
    }

    /// <summary>The file may say null where a list or a name belongs.</summary>
    private static PermissionGroup Clean(PermissionGroup? group) => new()
    {
        InheritedGroups = [.. (group?.InheritedGroups ?? []).Where(name => name is not null)],
        Permissions = [.. (group?.Permissions ?? []).Where(name => !string.IsNullOrWhiteSpace(name))],
    };

    private static bool TrySave(Dictionary<string, PermissionGroup> next)
    {
        if (file is null || unreadable) return false;
        try
        {
            Save(next);
            return true;
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            Log.Error($"{file} could not be saved: {error.Message}");
            return false;
        }
    }

    private static void Save(Dictionary<string, PermissionGroup> next)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(file!)!);
        string temporary = $"{file}.{Guid.NewGuid():N}.tmp";
        try
        {
            File.WriteAllText(temporary, JsonSerializer.Serialize(next, Format));
            File.Move(temporary, file!, overwrite: true);
        }
        finally { File.Delete(temporary); }
        groups = next;
        written = File.GetLastWriteTimeUtc(file!);
    }
}
