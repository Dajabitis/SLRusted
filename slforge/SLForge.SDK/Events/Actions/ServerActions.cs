using System.Globalization;
using System.Text.Json.Nodes;

namespace SLForge.SDK.Events;

/// <summary>Where a command was typed. The game's <c>CommandType</c>.</summary>
public enum CommandPlace
{
    ServerConsole = 0,
    RemoteAdmin = 1,
    /// <summary>A player's own console, where commands start with a dot.</summary>
    PlayerConsole = 2,
}

/// <summary>How the server writes a command, and its answer after it.</summary>
internal static class CommandText
{
    private const char Word = '\u001f';
    internal const char Answer = '\u001e';

    internal static string[] Words(string text) => text.Split(Answer)[0].Split(Word);

    internal static string Join(string name, IEnumerable<string> arguments)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(name);
        return string.Join(Word, arguments.Prepend(name).Select(word => word.Replace(Word, ' ').Replace(Answer, ' ')));
    }
}

/// <summary>A command that somebody has typed. Without a player for the server.</summary>
public sealed class CommandExecutingEvent : ActionEvent
{
    public CommandPlace Place => (CommandPlace)About.Subject.ItemType;
    /// <summary>False for a command that the server and the plugins do not have.</summary>
    public bool Exists => About.Subject.IsSet;
    /// <summary>As it was typed. Another name runs that command instead.</summary>
    public string Name
    {
        get => CommandText.Words(About.Effect)[0];
        set => Changing.Effect = CommandText.Join(value, Arguments);
    }
    public IReadOnlyList<string> Arguments
    {
        get => CommandText.Words(About.Effect)[1..];
        set => Changing.Effect = CommandText.Join(Name, value);
    }
}

/// <summary>A command that has run. Without a player for the server.</summary>
public sealed class CommandExecutedEvent : ActionEvent
{
    public CommandPlace Place => (CommandPlace)About.Subject.ItemType;
    public string Name => CommandText.Words(About.Effect)[0];
    public IReadOnlyList<string> Arguments => CommandText.Words(About.Effect)[1..];
    public bool IsSuccess => About.Detail != 0;
    public string Answer => About.Effect[(About.Effect.IndexOf(CommandText.Answer) + 1)..];
}

/// <summary>A message in the chat of the staff. Without a player for the server.</summary>
public sealed class AdminChatSendingEvent : ActionEvent
{
    public string Message { get => About.Effect; set => Changing.Effect = value; }
}

/// <summary>A ban in the server's files.</summary>
/// <param name="PlayerName">Of who is banned, as far as it is known.</param>
/// <param name="Id">The user id, or the address.</param>
/// <param name="Issuer">The name of who gave it.</param>
public sealed record BanRecord(string PlayerName, string Id, DateTime IssuedAt, DateTime EndsAt, string Reason, string Issuer)
{
    internal static BanRecord? Read(string line) => line.Split(';') is [var name, var id, var ends, var reason, var issuer, var issued]
        ? new(name, id, Time(issued), Time(ends), reason, issuer) : null;

    /// <summary>The line of the file.</summary>
    internal string Line => string.Join(';', Field(PlayerName), Field(Id), Ticks(EndsAt), Field(Reason), Field(Issuer), Ticks(IssuedAt));

    private static string Field(string text) => text.Replace(';', ':').Replace('\r', ' ').Replace('\n', ' ');
    private static string Ticks(DateTime time) => time.ToUniversalTime().Ticks.ToString(CultureInfo.InvariantCulture);
    private static DateTime Time(string ticks) => new(long.TryParse(ticks, CultureInfo.InvariantCulture, out long count)
        ? Math.Clamp(count, DateTime.MinValue.Ticks, DateTime.MaxValue.Ticks) : 0, DateTimeKind.Utc);
}

/// <summary>A ban for somebody who has none: one event for the user id and one for the address, also when they are
/// offline. <see cref="PlayerSubscriptions.Banning"/> is for players on the server and comes before it.</summary>
public sealed class BanIssuingEvent : ActionEvent
{
    /// <summary>The ban is for an address, not for a user id.</summary>
    public bool IsAddress => About.Subject.ItemType == 1;
    /// <summary>To change it: <c>e.Ban = e.Ban with { Reason = "…" }</c>.</summary>
    public BanRecord Ban { get => BanRecord.Read(About.Effect)!; set => Changing.Effect = value.Line; }
}

/// <summary>A ban in place of one that somebody has already.</summary>
public sealed class BanUpdatingEvent : ActionEvent
{
    /// <summary>The ban is for an address, not for a user id.</summary>
    public bool IsAddress => About.Subject.ItemType == 1;
    /// <summary>To change it: <c>e.Ban = e.Ban with { Reason = "…" }</c>.</summary>
    public BanRecord Ban
    {
        get => BanRecord.Read(About.Effect.Split('\n')[0])!;
        set => Changing.Effect = $"{value.Line}\n{About.Effect.Split('\n')[1]}";
    }
    public BanRecord OldBan => BanRecord.Read(About.Effect.Split('\n')[1])!;
}

/// <summary>A ban that somebody ends. Not for one that runs out.</summary>
public sealed class BanRevokingEvent : ActionEvent
{
    /// <summary>The ban is for an address, not for a user id.</summary>
    public bool IsAddress => About.Subject.ItemType == 1;
    /// <summary>Null when there is no such ban.</summary>
    public BanRecord? Ban => BanRecord.Read(About.Effect);
}

/// <summary>The sides that respawn in waves. The game's <c>Faction</c>.</summary>
public enum WaveFaction
{
    /// <summary>Scientists and the Foundation's forces.</summary>
    Foundation = 1,
    /// <summary>Class-D and the Chaos Insurgency.</summary>
    Insurgency = 2,
}

public enum ObjectiveKind { KillEnemy = 0, Escape = 1, ActivateGenerator = 2, PickUpScpItem = 3, DamageScp = 4 }

/// <summary>Something that a player has achieved and that brings their faction's next wave closer.</summary>
public sealed class ObjectiveCompletingEvent : ActionEvent
{
    public ObjectiveKind Kind => (ObjectiveKind)About.Subject.ItemType;
    /// <summary>Who was killed or hurt, or the generator. 0 for the other kinds.</summary>
    public uint TargetNetId => About.Subject.NetId;
    /// <summary>Who gets the reward.</summary>
    public WaveFaction Faction { get => (WaveFaction)Get<int>("faction"); set => Set("faction", (int)value); }
    public float Influence { get => Get<float>("influence"); set => Set("influence", Finite(value)); }
    /// <summary>How much later the next wave comes; negative for earlier.</summary>
    public float Seconds { get => Get<float>("time"); set => Set("time", Finite(value)); }
    /// <summary>Whether players see it on their screen.</summary>
    public bool IsShown { get => Get<bool>("send"); set => Set("send", value); }
    /// <summary>For <see cref="ObjectiveKind.PickUpScpItem"/>, otherwise <see cref="ItemTypeId.None"/>.</summary>
    public ItemTypeId Item => (ItemTypeId)Get<int>("item");
    /// <summary>For <see cref="ObjectiveKind.Escape"/>, otherwise null.</summary>
    public RoleTypeId? OldRole => Kind == ObjectiveKind.Escape ? (RoleTypeId)Get<int>("old_role") : null;
    /// <summary>For <see cref="ObjectiveKind.Escape"/>, otherwise null.</summary>
    public RoleTypeId? NewRole => Kind == ObjectiveKind.Escape ? (RoleTypeId)Get<int>("new_role") : null;

    private JsonNode Worth => JsonNode.Parse(About.Effect)!;
    private T Get<T>(string name) => Worth[name]!.GetValue<T>();

    private void Set(string name, JsonNode value)
    {
        Question about = Changing;
        JsonNode worth = Worth;
        worth[name] = value;
        about.Effect = worth.ToJsonString();
    }

    private static float Finite(float value) =>
        float.IsFinite(value) ? value : throw new ArgumentOutOfRangeException(nameof(value), "This is not a number");
}

/// <summary>The influence of a faction is about to become something else. Without a player.</summary>
public sealed class InfluenceChangingEvent : ActionEvent
{
    public WaveFaction Faction { get => (WaveFaction)About.Changed; set => Changing.Changed = (int)value; }
    /// <summary>All that it will have, not what it gains.</summary>
    public float Influence { get => About.Duration; set => Changing.Duration = value; }
}

/// <summary>A faction has enough influence for another wave. Refused, it is asked about again when the influence
/// changes. Without a player.</summary>
public sealed class MilestoneReachingEvent : ActionEvent
{
    public WaveFaction Faction => (WaveFaction)About.Subject.ItemType;
    /// <summary>The influence it takes.</summary>
    public int Threshold => About.Subject.Detail;
    /// <summary>Which one it is, from 0.</summary>
    public int Index => About.Subject.Serial;
}

/// <summary>20 milliseconds of a voice.</summary>
public abstract class VoiceEvent : ActionEvent
{
    /// <summary>At most 512 bytes of Opus; what is longer or empty is not sent.</summary>
    public byte[] Sound { get => Convert.FromBase64String(About.Effect); set => Changing.Effect = Convert.ToBase64String(value); }
}

/// <summary>A player speaks, up to 50 times a second.</summary>
public sealed class VoiceSendingEvent : VoiceEvent
{
    public VoiceChannel Channel { get => (VoiceChannel)About.Changed; set => Changing.Changed = (int)value; }
}

/// <summary>One listener is about to hear a player, up to 50 times a second for each listener.</summary>
public sealed class VoiceReceivingEvent : VoiceEvent
{
    public uint ListenerNetId => About.Subject.NetId;
    public bool TryGetListener(out KnownPlayer listener) => TryGetKnown(ListenerNetId, out listener);
    /// <summary>Null when they would not hear it. With a channel they do.</summary>
    public VoiceChannel? Channel
    {
        get => About.Changed == 0 ? null : (VoiceChannel)About.Changed;
        set => Changing.Changed = (int)(value ?? 0);
    }
}
