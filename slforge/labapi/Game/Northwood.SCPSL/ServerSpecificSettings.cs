using UnityEngine;

namespace UserSettings.ServerSpecific;

// The client of this version has no such settings, so nothing is sent to it and everybody has the default.

public abstract class ServerSpecificSettingBase
{
    private protected ServerSpecificSettingBase(int? id, string? label, string? hint, byte collectionId, bool isServerOnly)
    {
        SettingId = id ?? label?.GetHashCode() ?? 0;
        (Label, HintDescription, CollectionId, IsServerOnly) = (label, hint, collectionId, isServerOnly);
    }

    public int SettingId { get; }
    public string? Label { get; }
    public string? HintDescription { get; }
    public byte CollectionId { get; }
    public bool IsServerOnly { get; }
    public abstract void ApplyDefaultValues();
}

public class SSGroupHeader : ServerSpecificSettingBase
{
    public SSGroupHeader(string label, bool reducedPadding = false, string? hint = null) : this(null, label, reducedPadding, hint) { }
    public SSGroupHeader(int? id, string label, bool reducedPadding = false, string? hint = null)
        : base(id, label, hint, byte.MaxValue, false) => ReducedPadding = reducedPadding;

    public bool ReducedPadding { get; }
    public override void ApplyDefaultValues() { }
}

public class SSTwoButtonsSetting : ServerSpecificSettingBase
{
    public SSTwoButtonsSetting(int? id, string label, string optionA, string optionB, bool defaultIsB = false, string? hint = null,
        byte collectionId = byte.MaxValue, bool isServerOnly = false) : base(id, label, hint, collectionId, isServerOnly) =>
        (OptionA, OptionB, DefaultIsB, SyncIsB) = (optionA, optionB, defaultIsB, defaultIsB);

    public string OptionA { get; }
    public string OptionB { get; }
    public bool DefaultIsB { get; }
    public bool SyncIsB { get; private set; }
    public bool SyncIsA => !SyncIsB;
    public override void ApplyDefaultValues() => SyncIsB = DefaultIsB;
}

public static class ServerSpecificSettingsSync
{
    public static ServerSpecificSettingBase[]? DefinedSettings { get; set; }

    /// <summary>Nobody can change a setting, so nothing is ever received.</summary>
    [NotYet]
    public static event Action<ReferenceHub, ServerSpecificSettingBase> ServerOnSettingValueReceived { add { } remove { } }

    [NotYet]
    public static void SendToAll() { }

    [NotYet]
    public static void SendToPlayer(ReferenceHub hub) { }

    /// <summary>What is defined, as it is by default. Null when it is not, where the game makes an empty one up.</summary>
    public static T? GetSettingOfUser<T>(ReferenceHub user, int id) where T : ServerSpecificSettingBase =>
        TryGetSettingOfUser(user, id, out T? setting) ? setting : null;

    public static bool TryGetSettingOfUser<T>(ReferenceHub user, int id, out T? result) where T : ServerSpecificSettingBase =>
        (result = DefinedSettings?.OfType<T>().FirstOrDefault(setting => setting.SettingId == id)) is not null;
}
