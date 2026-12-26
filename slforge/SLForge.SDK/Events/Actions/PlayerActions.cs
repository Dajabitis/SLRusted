using System.Globalization;
using System.Numerics;

namespace SLForge.SDK.Events;

/// <summary>A player who has no health left.</summary>
public sealed class PlayerDyingEvent : ActionEvent
{
    /// <summary>0 for none.</summary>
    public uint AttackerNetId => About.Hit.AttackerNetId;
    public DamageKind Kind => (DamageKind)About.Hit.Kind;
    public DamageTranslation Translation => (DamageTranslation)About.Hit.Translation;
    public float Damage => About.Hit.Damage;
    public RoleTypeId Role => (RoleTypeId)About.Hit.VictimRole;
    public Vector3 Position => About.Hit.VictimPosition;
    public bool TryGetAttacker(out KnownPlayer attacker) => TryGetKnown(AttackerNetId, out attacker);
}

/// <summary>A living player in the escape zone, again and again while they stand there.</summary>
public sealed class PlayerEscapingEvent : ActionEvent
{
    public RoleTypeId OldRole => (RoleTypeId)About.Subject.OldItemType;
    public RoleTypeId NewRole { get => (RoleTypeId)About.NewRole; set => Changing.NewRole = (int)value; }
    /// <summary>Null when the game would not let them escape. With a scenario they do.</summary>
    public EscapeScenario? Scenario
    {
        get => About.Detail == 0 ? null : (EscapeScenario)About.Detail;
        set => Changing.Detail = (int)(value ?? 0);
    }
}

public sealed class PlayerSpawningEvent : ActionEvent
{
    public RoleTypeId Role => (RoleTypeId)About.Subject.ItemType;
    public bool UsesSpawnPoint { get => About.Detail != 0; set => Changing.Detail = value ? 1 : 0; }
    public Vector3 Position { get => About.Position; set => Changing.Position = value; }
    /// <summary>In degrees, to the side.</summary>
    public float Rotation { get => About.Duration; set => Changing.Duration = value; }
}

/// <summary>What a role starts with. To give something else, refuse it and give that later.</summary>
public sealed class LoadoutReceivingEvent : ActionEvent
{
    public RoleTypeId Role => (RoleTypeId)About.Subject.ItemType;
    /// <summary>Whether the inventory is emptied first.</summary>
    public bool ResetsInventory => About.Subject.IsSet;
    public IReadOnlyList<ItemTypeId> Items => [.. Entries.Where(entry => entry.Length == 1).Select(entry => (ItemTypeId)entry[0])];
    public IReadOnlyDictionary<ItemTypeId, int> Ammo =>
        Entries.Where(entry => entry.Length == 2).ToDictionary(entry => (ItemTypeId)entry[0], entry => entry[1]);

    /// <summary>The server lists items as their number and ammo as <c>number:amount</c>.</summary>
    private IEnumerable<int[]> Entries => About.Effect.Split(' ', StringSplitOptions.RemoveEmptyEntries)
        .Select(entry => Array.ConvertAll(entry.Split(':'), number => int.Parse(number, CultureInfo.InvariantCulture)));
}

/// <summary>A kick. The player is the one who gets it.</summary>
public sealed class PlayerKickingEvent : ActionEvent
{
    /// <summary>0 for the server.</summary>
    public uint IssuerNetId => About.Subject.NetId;
    public string Reason { get => About.Effect; set => Changing.Effect = value; }
}

/// <summary>A ban. The player is the one who gets it.</summary>
public sealed class PlayerBanningEvent : ActionEvent
{
    /// <summary>0 for the server.</summary>
    public uint IssuerNetId => About.Subject.NetId;
    public string Reason { get => About.Effect; set => Changing.Effect = value; }
    public int Seconds { get => About.Detail; set => Changing.Detail = ArgumentChecks.NotNegative(value); }
}

/// <summary>A mute or its end. The player is the one who gets it.</summary>
public sealed class PlayerMutingEvent : ActionEvent
{
    /// <summary>0 for the server.</summary>
    public uint IssuerNetId => About.Subject.NetId;
    public bool IsIntercom => About.Subject.ItemType != 0;
    public bool IsMuted => About.Subject.IsSet;
}

/// <summary>A report from the player list.</summary>
public sealed class PlayerReportingEvent : ActionEvent
{
    public uint TargetNetId => About.Subject.NetId;
    public string Reason { get => About.Effect; set => Changing.Effect = value; }
    public bool TryGetTarget(out KnownPlayer target) => TryGetKnown(TargetNetId, out target);
}

/// <summary>An effect that starts, changes or ends.</summary>
public sealed class EffectChangingEvent : ActionEvent
{
    /// <summary>The name of the game's class, such as <c>Invigorated</c>.</summary>
    public string Effect => About.Effect[(About.Effect.LastIndexOf('.') + 1)..];
    /// <summary>0 ends the effect, and then stays 0.</summary>
    public byte Intensity { get => About.Intensity; set => Changing.Intensity = value; }
    /// <summary>In seconds. 0 is without an end.</summary>
    public float Seconds { get => About.Duration; set => Changing.Duration = value; }
}
