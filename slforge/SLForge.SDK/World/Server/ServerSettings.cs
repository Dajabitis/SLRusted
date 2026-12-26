using SLForge.SDK.Features.Players;

namespace SLForge.SDK.World;

/// <summary>What a player's game has reported: the value of a setting, or that its tab was opened or closed.</summary>
/// <param name="Type">The number that the game gives to the kind of setting. Null for the tab.</param>
/// <param name="Id">The setting. For the tab, the version of the settings that the player has.</param>
/// <param name="Value">As the game writes it.</param>
public readonly record struct SettingAnswer(int ConnectionId, byte? Type, int Id, byte[] Value, bool IsTabOpen);

/// <summary>
/// The server-specific settings in the players' menu, in the wire format of the game's
/// <c>SSSEntriesPack</c>. Version 15.0 public beta 2 of the client does not show them yet.
/// </summary>
public static class ServerSettings
{
    /// <summary>Which settings players may answer to. It sends nothing.</summary>
    public static void Define(ReadOnlySpan<byte> pack) => SlForgeGame.SettingsDefine(pack);

    /// <summary>Forgets the settings and takes them back from the players.</summary>
    public static void Clear() => SlForgeGame.SettingsClear();

    /// <summary>Replaces the settings that the player sees.</summary>
    public static bool TrySend(Player player, ReadOnlySpan<byte> pack) => SlForgeGame.SettingsSend(player.Handle, pack);

    /// <summary>Changes a setting that has been sent to the player, with the payload of <c>SSSUpdateMessage</c>.</summary>
    public static bool TryUpdate(Player player, int id, byte type, ReadOnlySpan<byte> payload) =>
        SlForgeGame.SettingsUpdate(player.Handle, id, type, payload);

    /// <summary>Takes the oldest answer that nobody has taken yet.</summary>
    public static bool TryTakeAnswer(out SettingAnswer answer) => SlForgeGame.SettingsNext(out answer);
}
