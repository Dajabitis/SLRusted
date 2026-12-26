extern alias sdk;
using Mirror;
using sdk::SLForge.SDK.World;
using TMPro;
using UnityEngine;

namespace UserSettings.ServerSpecific;

/// <summary>A setting that a plugin adds to the menu of the players.</summary>
public abstract class ServerSpecificSettingBase
{
    private protected ServerSpecificSettingBase(int? id, string? label, string? hint, byte collectionId = byte.MaxValue, bool isServerOnly = false)
    {
        SettingId = id ?? label!.GetStableHashCode();
        (Label, HintDescription, CollectionId, IsServerOnly) = (label, hint, collectionId, isServerOnly);
    }

    public enum UserResponseMode { None, ChangeOnly, AcquisitionAndChange }

    public int SettingId { get; private set; }
    public string? Label { get; protected set; }
    public string? HintDescription { get; protected set; }
    public byte CollectionId { get; protected set; }
    public bool IsServerOnly { get; protected set; }
    public virtual UserResponseMode ResponseMode => UserResponseMode.AcquisitionAndChange;
    public abstract string? DebugValue { get; }

    public ServerSpecificSettingBase? OriginalDefinition => ServerSpecificSettingsSync.DefinedSettings?
        .FirstOrDefault(defined => defined.SettingId == SettingId && defined.GetType() == GetType());

    public void SendHintUpdate(string? newHintDescription, bool applyOverride = true, Func<ReferenceHub, bool>? receiveFilter = null) =>
        SendUpdate(Label, newHintDescription, applyOverride, receiveFilter);

    public void SendLabelUpdate(string? newLabel, bool applyOverride = true, Func<ReferenceHub, bool>? receiveFilter = null) =>
        SendUpdate(newLabel, HintDescription, applyOverride, receiveFilter);

    public void SendUpdate(string? newLabel, string? newHintDescription, bool applyOverride = true, Func<ReferenceHub, bool>? receiveFilter = null)
    {
        if (applyOverride)
            (Label, HintDescription) = (newLabel, newHintDescription);
        SendUpdate(receiveFilter, null, true, newLabel, newHintDescription);
    }

    protected void SendUpdate(Func<ReferenceHub, bool>? receiveFilter, Action<NetworkWriter>? writeDerived, bool updateBase = false,
        string? newLabel = null, string? newHintDescription = null)
    {
        NetworkWriter writer = new();
        writer.WriteBool(updateBase);
        if (updateBase)
        {
            writer.WriteString(newLabel);
            writer.WriteString(newHintDescription);
        }
        writeDerived?.Invoke(writer);
        byte[] payload = [.. writer.Written];
        byte type = ServerSpecificSettingsSync.GetCodeFromType(GetType());
        foreach (ReferenceHub hub in ServerSpecificSettingsSync.Players(receiveFilter))
            ServerTurn.Do(() => ServerSettings.TryUpdate(hub.Player, SettingId, type, payload));
    }

    /// <summary>What the server knows of the setting of each player whom it has set itself.</summary>
    private protected void Assume<T>(Func<ReferenceHub, bool>? receiveFilter, Action<T> set) where T : ServerSpecificSettingBase
    {
        foreach (ReferenceHub hub in ReferenceHub.AllHubs)
            if (receiveFilter?.Invoke(hub) != false && ServerSpecificSettingsSync.TryGetSettingOfUser(hub, SettingId, out T? known))
                set(known!);
    }

    public virtual void SerializeEntry(NetworkWriter writer)
    {
        writer.WriteInt(SettingId);
        writer.WriteString(Label);
        writer.WriteString(HintDescription);
        writer.WriteByte(CollectionId);
        writer.WriteBool(IsServerOnly);
    }

    public virtual void SerializeValue(NetworkWriter writer) { }
    public virtual void DeserializeValue(NetworkReader reader) { }
    public virtual void OnUpdate() { }
    public abstract void ApplyDefaultValues();
    public override string ToString() => $"{GetType().Name} [ID: {SettingId}] Value: {DebugValue}";
    internal void SetId(int id) => SettingId = id;
}

public class SSGroupHeader : ServerSpecificSettingBase
{
    public SSGroupHeader(string label, bool reducedPadding = false, string? hint = null) : this(null, label, reducedPadding, hint) { }
    public SSGroupHeader(int? id, string? label, bool reducedPadding = false, string? hint = null) : base(id, label, hint) =>
        ReducedPadding = reducedPadding;

    public override UserResponseMode ResponseMode => UserResponseMode.None;
    public bool ReducedPadding { get; }
    public override string DebugValue => "N/A";
    public override void ApplyDefaultValues() { }

    public override void SerializeEntry(NetworkWriter writer)
    {
        base.SerializeEntry(writer);
        writer.WriteBool(ReducedPadding);
    }
}

public class SSKeybindSetting : ServerSpecificSettingBase
{
    public SSKeybindSetting(int? id, string? label, KeyCode suggestedKey = KeyCode.None, bool preventInteractionOnGui = true,
        bool allowSpectatorTrigger = true, string? hint = null, byte collectionId = byte.MaxValue) : base(id, label, hint, collectionId) =>
        (SuggestedKey, PreventInteractionOnGUI, AllowSpectatorTrigger) = (suggestedKey, preventInteractionOnGui, allowSpectatorTrigger);

    public bool SyncIsPressed { get; private set; }
    public bool PreventInteractionOnGUI { get; }
    public bool AllowSpectatorTrigger { get; }
    public KeyCode SuggestedKey { get; }
    /// <summary>Only the player's game knows it.</summary>
    public KeyCode AssignedKeyCode => KeyCode.None;
    public override string DebugValue => SyncIsPressed ? "Pressed" : "Released";
    public override void ApplyDefaultValues() => SyncIsPressed = false;
    public override void DeserializeValue(NetworkReader reader) => SyncIsPressed = reader.ReadBool();
    public override void SerializeValue(NetworkWriter writer) => writer.WriteBool(SyncIsPressed);

    public override void SerializeEntry(NetworkWriter writer)
    {
        base.SerializeEntry(writer);
        writer.WriteBool(PreventInteractionOnGUI);
        writer.WriteBool(AllowSpectatorTrigger);
        writer.WriteInt((int)SuggestedKey);
    }
}

public class SSDropdownSetting : ServerSpecificSettingBase
{
    public SSDropdownSetting(int? id, string? label, string[]? options, int defaultOptionIndex = 0,
        DropdownEntryType entryType = DropdownEntryType.Regular, string? hint = null, byte collectionId = byte.MaxValue, bool isServerOnly = false)
        : base(id, label, hint, collectionId, isServerOnly) => (Options, DefaultOptionIndex, EntryType) = (options ?? [], defaultOptionIndex, entryType);

    public enum DropdownEntryType { Regular, Scrollable, ScrollableLoop, Hybrid, HybridLoop }

    public string[] Options { get; private set; }
    public int DefaultOptionIndex { get; private set; }
    public DropdownEntryType EntryType { get; }
    public int SyncSelectionIndexRaw { get; internal set; }
    private string[] DefinedOptions => (OriginalDefinition as SSDropdownSetting)?.Options ?? [];
    public string SyncSelectionText => DefinedOptions is { Length: > 0 } options ? options[SyncSelectionIndexValidated] : string.Empty;
    public int SyncSelectionIndexValidated => Math.Clamp(SyncSelectionIndexRaw, 0, Math.Max(DefinedOptions.Length - 1, 0));
    public override string DebugValue => $"{SyncSelectionIndexRaw} ({SyncSelectionText})";
    public override void ApplyDefaultValues() => SyncSelectionIndexRaw = DefaultOptionIndex;
    public override void DeserializeValue(NetworkReader reader) => SyncSelectionIndexRaw = reader.ReadByte();
    public override void SerializeValue(NetworkWriter writer) => writer.WriteByte((byte)SyncSelectionIndexRaw);

    public override void SerializeEntry(NetworkWriter writer)
    {
        base.SerializeEntry(writer);
        writer.WriteByte((byte)DefaultOptionIndex);
        writer.WriteByte((byte)EntryType);
        WriteOptions(writer, Options);
    }

    private static void WriteOptions(NetworkWriter writer, string[] options)
    {
        writer.WriteByte(checked((byte)options.Length));
        foreach (string option in options)
            writer.WriteString(option);
    }

    public void SendValueUpdate(int newSelectionIndex, bool applyOverride = true, Func<ReferenceHub, bool>? receiveFilter = null)
    {
        if (!IsServerOnly)
            return;
        if (applyOverride)
            DefaultOptionIndex = newSelectionIndex;
        SendUpdate(receiveFilter, writer =>
        {
            writer.WriteByte(1);
            writer.WriteByte((byte)newSelectionIndex);
        });
        Assume<SSDropdownSetting>(receiveFilter, known => known.SyncSelectionIndexRaw = newSelectionIndex);
    }

    public void SendDropdownUpdate(string[] newOptions, bool applyOverride = true, Func<ReferenceHub, bool>? receiveFilter = null)
    {
        if (applyOverride)
            Options = newOptions;
        SendUpdate(receiveFilter, writer =>
        {
            writer.WriteByte(2);
            WriteOptions(writer, newOptions);
        });
    }
}

public class SSTwoButtonsSetting : ServerSpecificSettingBase
{
    public SSTwoButtonsSetting(int? id, string? label, string? optionA, string? optionB, bool defaultIsB = false, string? hint = null,
        byte collectionId = byte.MaxValue, bool isServerOnly = false) : base(id, label, hint, collectionId, isServerOnly) =>
        (OptionA, OptionB, DefaultIsB) = (optionA, optionB, defaultIsB);

    public bool SyncIsB { get; internal set; }
    public bool SyncIsA => !SyncIsB;
    public string? OptionA { get; private set; }
    public string? OptionB { get; private set; }
    public bool DefaultIsB { get; private set; }
    public override string DebugValue => SyncIsB ? "B" : "A";
    public override void ApplyDefaultValues() => SyncIsB = DefaultIsB;
    public override void DeserializeValue(NetworkReader reader) => SyncIsB = reader.ReadBool();
    public override void SerializeValue(NetworkWriter writer) => writer.WriteBool(SyncIsB);

    public override void SerializeEntry(NetworkWriter writer)
    {
        base.SerializeEntry(writer);
        writer.WriteString(OptionA);
        writer.WriteString(OptionB);
        writer.WriteBool(DefaultIsB);
    }

    public void SendValueUpdate(bool isB, bool applyOverride = true, Func<ReferenceHub, bool>? receiveFilter = null)
    {
        if (!IsServerOnly)
            return;
        if (applyOverride)
            DefaultIsB = isB;
        SendUpdate(receiveFilter, writer =>
        {
            writer.WriteByte(1);
            writer.WriteBool(isB);
        });
        Assume<SSTwoButtonsSetting>(receiveFilter, known => known.SyncIsB = isB);
    }

    public void SendTwoButtonUpdate(string optionA, string optionB, bool applyOverride = true, Func<ReferenceHub, bool>? receiveFilter = null)
    {
        if (applyOverride)
            (OptionA, OptionB) = (optionA, optionB);
        SendUpdate(receiveFilter, writer =>
        {
            writer.WriteByte(2);
            writer.WriteString(optionA);
            writer.WriteString(optionB);
        });
    }
}

public class SSSliderSetting : ServerSpecificSettingBase
{
    public SSSliderSetting(int? id, string? label, float minValue, float maxValue, float defaultValue = 0, bool integer = false,
        string valueToStringFormat = "0.##", string finalDisplayFormat = "{0}", string? hint = null, byte collectionId = byte.MaxValue,
        bool isServerOnly = false) : base(id, label, hint, collectionId, isServerOnly)
    {
        (MinValue, MaxValue, DefaultValue) = (minValue, maxValue, Mathf.Clamp(defaultValue, minValue, maxValue));
        (Integer, ValueToStringFormat) = (integer, valueToStringFormat);
        FinalDisplayFormat = finalDisplayFormat.Contains('0') ? finalDisplayFormat : finalDisplayFormat + "{0}";
    }

    public float SyncFloatValue { get; set; }
    public int SyncIntValue => Mathf.RoundToInt(SyncFloatValue);
    public bool SyncDragging { get; set; }
    public float DefaultValue { get; private set; }
    public float MinValue { get; private set; }
    public float MaxValue { get; private set; }
    public bool Integer { get; private set; }
    public string ValueToStringFormat { get; private set; }
    public string FinalDisplayFormat { get; private set; }
    public override string DebugValue => SyncFloatValue.ToString();
    public override void ApplyDefaultValues() => SyncFloatValue = DefaultValue;

    public override void DeserializeValue(NetworkReader reader)
    {
        SyncFloatValue = reader.ReadFloat();
        SyncDragging = reader.ReadBool();
    }

    public override void SerializeValue(NetworkWriter writer)
    {
        writer.WriteFloat(SyncFloatValue);
        writer.WriteBool(SyncDragging);
    }

    public override void SerializeEntry(NetworkWriter writer)
    {
        base.SerializeEntry(writer);
        writer.WriteFloat(DefaultValue);
        WriteRange(writer, MinValue, MaxValue, Integer, ValueToStringFormat, FinalDisplayFormat);
    }

    private static void WriteRange(NetworkWriter writer, float min, float max, bool integer, string valueToStringFormat, string finalDisplayFormat)
    {
        writer.WriteFloat(min);
        writer.WriteFloat(max);
        writer.WriteBool(integer);
        writer.WriteString(valueToStringFormat);
        writer.WriteString(finalDisplayFormat);
    }

    public void SendValueUpdate(float newValue, bool applyOverride = true, Func<ReferenceHub, bool>? receiveFilter = null)
    {
        if (!IsServerOnly)
            return;
        if (applyOverride)
            DefaultValue = newValue;
        SendUpdate(receiveFilter, writer =>
        {
            writer.WriteByte(1);
            writer.WriteFloat(newValue);
        });
        Assume<SSSliderSetting>(receiveFilter, known => known.SyncFloatValue = newValue);
    }

    public void SendSliderUpdate(float min, float max, bool integer, string valueToStringFormat, string finalDisplayFormat,
        bool applyOverride = true, Func<ReferenceHub, bool>? receiveFilter = null)
    {
        if (applyOverride)
            (MinValue, MaxValue, Integer, ValueToStringFormat, FinalDisplayFormat) = (min, max, integer, valueToStringFormat, finalDisplayFormat);
        SendUpdate(receiveFilter, writer =>
        {
            writer.WriteByte(2);
            WriteRange(writer, min, max, integer, valueToStringFormat, finalDisplayFormat);
        });
    }
}

public class SSPlaintextSetting : ServerSpecificSettingBase
{
    public SSPlaintextSetting(int? id, string? label, string placeholder = "...", int characterLimit = 64,
        TMP_InputField.ContentType contentType = TMP_InputField.ContentType.Standard, string? hint = null, byte collectionId = byte.MaxValue,
        bool isServerOnly = false) : base(id, label, hint, collectionId, isServerOnly) =>
        (Placeholder, CharacterLimit, ContentType) = (placeholder, characterLimit, contentType);

    public string? SyncInputText { get; internal set; }
    public string Placeholder { get; private set; }
    public string? DefaultText { get; private set; }
    public TMP_InputField.ContentType ContentType { get; private set; }
    public int CharacterLimit { get; private set; }
    public override string? DebugValue => SyncInputText;
    public override void ApplyDefaultValues() => SyncInputText = IsServerOnly ? DefaultText : string.Empty;
    public override void DeserializeValue(NetworkReader reader) => SyncInputText = Shorten(reader.ReadString());
    public override void SerializeValue(NetworkWriter writer) => writer.WriteString(SyncInputText);

    public override void SerializeEntry(NetworkWriter writer)
    {
        base.SerializeEntry(writer);
        writer.WriteString(DefaultText);
        writer.WriteString(Placeholder);
        writer.WriteUShort((ushort)CharacterLimit);
        writer.WriteByte((byte)ContentType);
    }

    private string Shorten(string? text)
    {
        int limit = (OriginalDefinition as SSPlaintextSetting ?? this).CharacterLimit;
        return text is null ? string.Empty : text.Length > limit ? text[..limit] : text;
    }

    public void SendValueUpdate(string? text, bool applyOverride = true, Func<ReferenceHub, bool>? receiveFilter = null)
    {
        if (!IsServerOnly)
            return;
        string sent = Shorten(text);
        if (applyOverride)
            DefaultText = sent;
        SendUpdate(receiveFilter, writer =>
        {
            writer.WriteByte(2);
            writer.WriteString(sent);
        });
        Assume<SSPlaintextSetting>(receiveFilter, known => known.SyncInputText = sent);
    }

    public void SendClearRequest(Func<ReferenceHub, bool>? receiveFilter = null) => SendUpdate(receiveFilter, writer => writer.WriteByte(1));

    public void SendPlaintextUpdate(string placeholder, ushort characterLimit, TMP_InputField.ContentType contentType, bool applyOverride = true,
        Func<ReferenceHub, bool>? receiveFilter = null)
    {
        if (applyOverride)
            (Placeholder, CharacterLimit, ContentType) = (placeholder, characterLimit, contentType);
        SendUpdate(receiveFilter, writer =>
        {
            writer.WriteByte(3);
            writer.WriteString(placeholder);
            writer.WriteUShort(characterLimit);
            writer.WriteByte((byte)contentType);
        });
    }
}

public class SSButton : ServerSpecificSettingBase
{
    public SSButton(int? id, string? label, string? buttonText, float? holdTimeSeconds = null, string? hint = null) : base(id, label, hint) =>
        (ButtonText, HoldTimeSeconds) = (buttonText, Math.Max(holdTimeSeconds ?? 0, 0));

    public readonly System.Diagnostics.Stopwatch SyncLastPress = new();
    public float HoldTimeSeconds { get; private set; }
    public string? ButtonText { get; private set; }
    public override UserResponseMode ResponseMode => UserResponseMode.ChangeOnly;
    public override string DebugValue => SyncLastPress.IsRunning ? $"Pressed {SyncLastPress.Elapsed} ago" : "Never pressed";
    public override void ApplyDefaultValues() => SyncLastPress.Reset();
    public override void DeserializeValue(NetworkReader reader) => SyncLastPress.Restart();

    public override void SerializeEntry(NetworkWriter writer)
    {
        base.SerializeEntry(writer);
        writer.WriteFloat(HoldTimeSeconds);
        writer.WriteString(ButtonText);
    }

    public void SendButtonUpdate(string newText, float newHoldTime, bool applyOverride = true, Func<ReferenceHub, bool>? receiveFilter = null)
    {
        if (applyOverride)
            (ButtonText, HoldTimeSeconds) = (newText, newHoldTime);
        SendUpdate(receiveFilter, writer =>
        {
            writer.WriteString(newText);
            writer.WriteFloat(newHoldTime);
        });
    }
}

public class SSTextArea : ServerSpecificSettingBase
{
    public SSTextArea(int? id, string? content, FoldoutMode foldoutMode = FoldoutMode.NotCollapsable, string? collapsedText = null,
        TextAlignmentOptions textAlignment = TextAlignmentOptions.TopLeft) : base(id, content, collapsedText) =>
        (Foldout, AlignmentOptions) = (foldoutMode, textAlignment);

    public enum FoldoutMode { NotCollapsable, CollapseOnEntry, ExtendOnEntry, CollapsedByDefault, ExtendedByDefault }

    public override UserResponseMode ResponseMode => UserResponseMode.None;
    public FoldoutMode Foldout { get; }
    public TextAlignmentOptions AlignmentOptions { get; }
    public override string DebugValue => "N/A";
    public override void ApplyDefaultValues() { }

    public override void SerializeEntry(NetworkWriter writer)
    {
        base.SerializeEntry(writer);
        writer.WriteByte((byte)Foldout);
        writer.WriteInt((int)AlignmentOptions);
    }

    public void SendTextUpdate(string newText, bool applyOverride = true, Func<ReferenceHub, bool>? receiveFilter = null) =>
        SendLabelUpdate(newText, applyOverride, receiveFilter);
}

/// <summary>Which settings a player has, and whether they look at them.</summary>
public readonly struct SSSUserStatusReport(int ver, bool tabOpen) : NetworkMessage
{
    public readonly int Version = ver;
    public readonly bool TabOpen = tabOpen;
}

public static class ServerSpecificSettingsSync
{
    /// <summary>In the order of the numbers that the game sends for them.</summary>
    private static readonly (Type Type, Func<ServerSpecificSettingBase> Create)[] Kinds =
    [
        (typeof(SSGroupHeader), () => new SSGroupHeader(0, null)),
        (typeof(SSKeybindSetting), () => new SSKeybindSetting(0, null)),
        (typeof(SSDropdownSetting), () => new SSDropdownSetting(0, null, null)),
        (typeof(SSTwoButtonsSetting), () => new SSTwoButtonsSetting(0, null, null, null)),
        (typeof(SSSliderSetting), () => new SSSliderSetting(0, null, 0, 0)),
        (typeof(SSPlaintextSetting), () => new SSPlaintextSetting(0, null)),
        (typeof(SSButton), () => new SSButton(0, null, null)),
        (typeof(SSTextArea), () => new SSTextArea(0, null)),
    ];

    private static readonly Dictionary<ReferenceHub, List<ServerSpecificSettingBase>> Received = [];
    private static readonly Dictionary<ReferenceHub, SSSUserStatusReport> Statuses = [];
    private static bool _isUsed;

    public static int Version = 1;

    /// <summary>What players may answer to.</summary>
    public static ServerSpecificSettingBase[]? DefinedSettings
    {
        get;
        set
        {
            field = value;
            Define();
        }
    }

    public static Predicate<ReferenceHub>? SendOnJoinFilter { get; set; }

    public static event Action<ReferenceHub, ServerSpecificSettingBase>? ServerOnSettingValueReceived;
    public static event Action<ReferenceHub, SSSUserStatusReport>? ServerOnStatusReceived;

    public static T GetSettingOfUser<T>(ReferenceHub user, int id) where T : ServerSpecificSettingBase =>
        TryGetSettingOfUser(user, id, out T? known) ? known! : (T)Add(user, typeof(T), id);

    public static bool TryGetSettingOfUser<T>(ReferenceHub user, int id, out T? result) where T : ServerSpecificSettingBase =>
        (result = Received.GetValueOrDefault(user)?.OfType<T>().FirstOrDefault(known => known.SettingId == id)) is not null;

    public static int GetUserVersion(ReferenceHub user) => Statuses.GetValueOrDefault(user).Version;
    public static bool IsTabOpenForUser(ReferenceHub user) => Statuses.GetValueOrDefault(user).TabOpen;

    public static byte GetCodeFromType(Type type) => Array.FindIndex(Kinds, kind => kind.Type == type) is var code and >= 0
        ? (byte)code
        : throw new ArgumentException($"{type.FullName} is not a supported server-specific setting serializer.", nameof(type));

    public static Type GetTypeFromCode(byte header) => Kinds[header].Type;
    public static ServerSpecificSettingBase CreateInstance(Type t) => Kinds[GetCodeFromType(t)].Create();

    public static void SendToAll() => SendToPlayersConditionally(_ => true);

    public static void SendToPlayersConditionally(Func<ReferenceHub, bool> filter)
    {
        byte[] pack = Define();
        foreach (ReferenceHub hub in Players(filter))
            Send(hub, pack);
    }

    public static void SendToPlayer(ReferenceHub hub) => Send(hub, Define());

    public static void SendToPlayer(ReferenceHub hub, ServerSpecificSettingBase[]? collection, int? versionOverride = null)
    {
        Define();
        Send(hub, Pack(collection, versionOverride ?? Version));
    }

    /// <summary>Dummies and the server itself have no menu.</summary>
    internal static IEnumerable<ReferenceHub> Players(Func<ReferenceHub, bool>? filter) =>
        ReferenceHub.AllHubs.Where(hub => hub.Player.ConnectionId > 0 && filter?.Invoke(hub) != false);

    private static void Send(ReferenceHub hub, byte[] pack)
    {
        if (hub.Player.ConnectionId > 0)
            ServerTurn.Do(() => ServerSettings.TrySend(hub.Player, pack));
    }

    /// <summary>Plugins may also have changed what is in the array, so this comes before everything that is sent.</summary>
    private static byte[] Define()
    {
        _isUsed = true;
        byte[] pack = Pack(DefinedSettings, Version);
        ServerTurn.Do(() => ServerSettings.Define(pack));
        return pack;
    }

    private static byte[] Pack(ServerSpecificSettingBase[]? settings, int version)
    {
        settings ??= [];
        if (settings.Length > byte.MaxValue)
            throw new InvalidOperationException($"The game can send {byte.MaxValue} settings at most, not {settings.Length}");
        NetworkWriter writer = new();
        writer.WriteInt(version);
        writer.WriteByte((byte)settings.Length);
        foreach (ServerSpecificSettingBase setting in settings)
        {
            writer.WriteByte(GetCodeFromType(setting.GetType()));
            setting.SerializeEntry(writer);
        }
        return [.. writer.Written];
    }

    private static ServerSpecificSettingBase Add(ReferenceHub user, Type type, int id)
    {
        ServerSpecificSettingBase setting = CreateInstance(type);
        setting.SetId(id);
        setting.ApplyDefaultValues();
        if (!Received.TryGetValue(user, out var known))
            Received.Add(user, known = []);
        known.Add(setting);
        return setting;
    }

    internal static void Welcome(ReferenceHub hub)
    {
        if (DefinedSettings is not null && SendOnJoinFilter?.Invoke(hub) != false)
            SendToPlayer(hub);
    }

    internal static void Forget(ReferenceHub hub)
    {
        Received.Remove(hub);
        Statuses.Remove(hub);
    }

    /// <summary>Once a frame: tells plugins what players have answered.</summary>
    internal static void Update(Action<Exception> failed)
    {
        if (!_isUsed)
            return;
        while (ServerSettings.TryTakeAnswer(out SettingAnswer answer))
        {
            if (ReferenceHub.AllHubs.FirstOrDefault(known => known.Player.ConnectionId == answer.ConnectionId) is not { } hub)
                continue;
            try
            {
                if (answer.Type is not { } code)
                {
                    SSSUserStatusReport status = new(answer.Id, answer.IsTabOpen);
                    Statuses[hub] = status;
                    ServerOnStatusReceived?.Invoke(hub, status);
                    continue;
                }
                Type type = GetTypeFromCode(code);
                ServerSpecificSettingBase setting = Received.GetValueOrDefault(hub)?
                    .FirstOrDefault(known => known.SettingId == answer.Id && known.GetType() == type) ?? Add(hub, type, answer.Id);
                setting.DeserializeValue(new NetworkReader(answer.Value));
                ServerOnSettingValueReceived?.Invoke(hub, setting);
            }
            catch (Exception e) { failed(e); }
        }
        foreach (ServerSpecificSettingBase setting in DefinedSettings ?? [])
        {
            try { setting.OnUpdate(); }
            catch (Exception e) { failed(e); }
        }
    }

    /// <summary>The plugins are gone, so players lose the settings.</summary>
    internal static void Clear()
    {
        if (!_isUsed)
            return;
        DefinedSettings = null;
        SendOnJoinFilter = null;
        ServerOnSettingValueReceived = null;
        ServerOnStatusReceived = null;
        Received.Clear();
        Statuses.Clear();
        _isUsed = false;
        ServerSettings.Clear();
    }
}
