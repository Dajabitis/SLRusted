using SLForge.SDK.Events;

namespace SLForge.LabApi.Scanner;

/// <summary>LabAPI's events as <c>PlayerEvents.Joined</c>.</summary>
internal static class LabApiEvents
{
    private static readonly string[] Groups =
        ["Player", "Server", "Warhead", "Objective", "Scp049", "Scp0492", "Scp079", "Scp096", "Scp106", "Scp127", "Scp173", "Scp3114", "Scp914", "Scp939"];

    /// <summary>
    /// SLForge's event for the same moment, by name and description; what it carries can still
    /// differ. An event that a plugin can cancel only counts when ours can be cancelled too.
    /// </summary>
    private static readonly Dictionary<string, EventKind> Closest = new(StringComparer.Ordinal)
    {
        ["PlayerEvents.ActivatedGenerator"] = EventKind.GeneratorStarted,
        ["PlayerEvents.CancelledUsingItem"] = EventKind.ItemUseCancelled,
        ["PlayerEvents.ChangedItem"] = EventKind.ItemSelected,
        ["PlayerEvents.ChangedRole"] = EventKind.RoleChanged,
        ["PlayerEvents.ChangedSpectator"] = EventKind.SpectatingTargetChanged,
        ["PlayerEvents.ChangingRole"] = EventKind.BeforeRoleChange,
        ["PlayerEvents.ClosedGenerator"] = EventKind.GeneratorDoorToggled,
        ["PlayerEvents.Cuffed"] = EventKind.PlayerHandcuffed,
        ["PlayerEvents.DeactivatedGenerator"] = EventKind.GeneratorActivationStopped,
        ["PlayerEvents.Death"] = EventKind.PlayerDied,
        ["PlayerEvents.DroppedItem"] = EventKind.ItemDropped,
        ["PlayerEvents.DryFiredWeapon"] = EventKind.DryFired,
        ["PlayerEvents.EnteredPocketDimension"] = EventKind.PocketDimensionCaptured,
        ["PlayerEvents.Escaped"] = EventKind.PlayerEscaped,
        ["PlayerEvents.Hurt"] = EventKind.AfterDamage,
        ["PlayerEvents.Hurting"] = EventKind.BeforeDamage,
        ["PlayerEvents.InteractedDoor"] = EventKind.DoorInteracted,
        ["PlayerEvents.InteractedElevator"] = EventKind.ElevatorUsed,
        ["PlayerEvents.InteractedLocker"] = EventKind.LockerToggled,
        ["PlayerEvents.InteractedToy"] = EventKind.AdminToyInteracted,
        ["PlayerEvents.Joined"] = EventKind.PlayerJoined,
        ["PlayerEvents.Left"] = EventKind.PlayerLeaving,
        ["PlayerEvents.Muted"] = EventKind.MuteFlagsChanged,
        ["PlayerEvents.OpenedGenerator"] = EventKind.GeneratorDoorToggled,
        ["PlayerEvents.PickedUpItem"] = EventKind.ItemPickedUp,
        ["PlayerEvents.ReloadedWeapon"] = EventKind.ReloadCompleted,
        ["PlayerEvents.ShotWeapon"] = EventKind.ShotFired,
        ["PlayerEvents.ThrewProjectile"] = EventKind.ThrowableThrown,
        ["PlayerEvents.ToggledRadio"] = EventKind.RadioToggled,
        ["PlayerEvents.Uncuffed"] = EventKind.PlayerHandcuffsRemoved,
        ["PlayerEvents.UnlockedGenerator"] = EventKind.GeneratorUnlocked,
        ["PlayerEvents.UnlockedWarheadButton"] = EventKind.WarheadPanelUnlocked,
        ["PlayerEvents.Unmuted"] = EventKind.MuteFlagsChanged,
        ["PlayerEvents.UpdatedEffect"] = EventKind.EffectStateChanged,
        ["PlayerEvents.UsedItem"] = EventKind.ItemUseCompleted,
        ["ServerEvents.LczDecontaminationAnnounced"] = EventKind.DecontaminationPhaseChanged,
        ["ServerEvents.ProjectileExploded"] = EventKind.GrenadeExploded,
        ["ServerEvents.RoundEnded"] = EventKind.RoundEnded,
        ["ServerEvents.RoundRestarted"] = EventKind.RoundRestarted,
        ["ServerEvents.RoundStarted"] = EventKind.RoundStarted,
        ["ServerEvents.WaveRespawned"] = EventKind.WaveSpawned,
        ["WarheadEvents.Detonated"] = EventKind.WarheadDetonated,
        ["WarheadEvents.Started"] = EventKind.WarheadStarted,
        ["WarheadEvents.Stopped"] = EventKind.WarheadCancelled,
    };

    public static string? InSlForge(string name) =>
        Closest.TryGetValue(name, out EventKind kind) ? kind.ToString()
        // An SDK event without a number.
        : name == "ServerEvents.WaitingForPlayers" ? "WaitingForPlayersEntered"
        : null;

    /// <summary>
    /// The event behind a member of a handler class: LabAPI had C# events (<c>add_Joined</c>) and
    /// now has fields (<c>Joined</c>). Methods that raise one (<c>OnJoined</c>) are not it.
    /// </summary>
    public static string? FromMember(string name)
    {
        if (name.StartsWith("add_", StringComparison.Ordinal))
            return name[4..];
        bool raises = name.StartsWith("On", StringComparison.Ordinal) && name.Length > 2 && char.IsUpper(name[2]);
        return raises || name.StartsWith("remove_", StringComparison.Ordinal) || name.StartsWith('.') ? null : name;
    }

    /// <summary><c>PlayerJoined</c>, of <c>CustomEventsHandler.OnPlayerJoined</c>.</summary>
    public static string FromOverride(string name)
    {
        string? group = Groups.OrderByDescending(g => g.Length).FirstOrDefault(g => name.StartsWith(g, StringComparison.Ordinal));
        return group == null ? name : $"{group}Events.{name[group.Length..]}";
    }
}
