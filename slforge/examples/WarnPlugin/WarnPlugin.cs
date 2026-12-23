using System.Text.Json;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

public sealed class WarnConfig
{
    /// <summary>{0} is the reason, {1} the number of warnings the player has.</summary>
    public string Message { get; set; } = "<color=red>You have been warned:</color> {0} (warnings: {1})";
    public int MessageSeconds { get; set; } = 10;
}

/// <summary>One warning, as stored in warns.json.</summary>
public sealed record Warn(string Reason, string By, DateTimeOffset At);

/// <summary>
/// <c>warn &lt;player&gt; &lt;reason&gt;</c>, <c>warns &lt;player&gt;</c> and <c>unwarn &lt;player&gt;</c>.
/// The SDK does not expose user IDs, so warnings belong to nicknames: a player who changes
/// theirs starts without any.
/// </summary>
public sealed class WarnPlugin : Plugin<WarnConfig>
{
    Dictionary<string, List<Warn>> warns = new();

    string? StorePath => DataDirectory is null ? null : Path.Combine(DataDirectory, "warns.json");

    protected override void OnPluginEnabled()
    {
        if (File.Exists(StorePath))
            warns = JsonSerializer.Deserialize<Dictionary<string, List<Warn>>>(File.ReadAllText(StorePath)) ?? new();

        Register("warn", 2, "warn <player> <reason>", (command, player) =>
        {
            var warn = new Warn(string.Join(' ', command.Args.Skip(1)), SenderName(command), DateTimeOffset.Now);
            if (!warns.TryGetValue(player.Nickname, out var list))
                warns[player.Nickname] = list = new();
            list.Add(warn);
            Save();
            player.TrySendBroadcast(string.Format(Config.Message, warn.Reason, list.Count), Config.MessageSeconds);
            Log.Info($"{warn.By} warned {player.Nickname}: {warn.Reason} (warnings: {list.Count})");
        });

        Register("warns", 1, "warns <player>", (_, player) =>
        {
            var list = warns.GetValueOrDefault(player.Nickname) ?? new();
            Log.Info($"{player.Nickname} has {list.Count} warnings");
            foreach (var warn in list)
                Log.Info($"  {warn.At:yyyy-MM-dd HH:mm} by {warn.By}: {warn.Reason}");
        });

        Register("unwarn", 1, "unwarn <player>", (command, player) =>
        {
            if (!warns.TryGetValue(player.Nickname, out var list))
            {
                Log.Info($"{player.Nickname} has no warnings");
                return;
            }
            list.RemoveAt(list.Count - 1);
            if (list.Count == 0) warns.Remove(player.Nickname);
            Save();
            Log.Info($"{SenderName(command)} removed the last warning of {player.Nickname} (warnings: {list.Count})");
        });

        Log.Info($"enabled, {warns.Count} players have warnings");
    }

    // A command replies at once; players can only be looked up in the owner work it queues.
    void Register(string name, int arguments, string usage, Action<PluginCommandContext, Player> run) =>
        Commands.RegisterAdmin(name, AdminPermission.KickingAndShortTermBanning, command =>
        {
            if (command.Args.Count < arguments) return $"Usage: {usage}";
            return TryPostToOwner(() =>
            {
                if (Player.Find(command.Args[0]) is { } player) run(command, player);
                else Log.Warn($"{name}: no single player matches '{command.Args[0]}'");
            }) ? "Done, see the server console." : "The server is busy, try again.";
        });

    static string SenderName(PluginCommandContext command) =>
        command.ConnectionId is { } id && Player.TryGetByConnectionId(id, out var sender) ? sender.Nickname : "Server";

    void Save()
    {
        if (StorePath is not { } path) return;
        Directory.CreateDirectory(DataDirectory!);
        // A crash in the middle of writing must not lose the old warnings.
        File.WriteAllText(path + ".new", JsonSerializer.Serialize(warns, new JsonSerializerOptions { WriteIndented = true }));
        File.Move(path + ".new", path, overwrite: true);
    }
}
