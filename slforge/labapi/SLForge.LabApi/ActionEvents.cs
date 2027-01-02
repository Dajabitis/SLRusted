extern alias sdk;
using Cassie;
using Hazards;
using Interactables.Interobjects.DoorUtils;
using InventorySystem.Items;
using LabApi.Events;
using LabApi.Events.Arguments.Interfaces;
using LabApi.Events.Arguments.PlayerEvents;
using LabApi.Events.Handlers;
using LabApi.Features.Wrappers;
using MapGeneration;
using MapGeneration.Distributors;
using PlayerRoles;
using PlayerRoles.PlayableScps.Scp939;
using Scp914;
using sdk::SLForge.SDK.World;
using UnityEngine;
using Camera = LabApi.Features.Wrappers.Camera;
using Door = LabApi.Features.Wrappers.Door;
using Generator = LabApi.Features.Wrappers.Generator;
using Elevator = LabApi.Features.Wrappers.Elevator;
using FacilityZone = MapGeneration.FacilityZone;
using GeneratorColliderId = MapGeneration.Distributors.GeneratorBase.GeneratorColliderId;
using RadioRangeLevel = InventorySystem.Items.Radio.RadioMessages.RadioRangeLevel;
using Room = LabApi.Features.Wrappers.Room;

namespace SLForge.LabApi;

/// <summary>Asks the plugins about everything that comes as <see cref="DecisionKinds.Action"/>.</summary>
internal static class ActionEvents
{
    private static readonly IHandlers[] Events =
    [
        PlayerEvents.DroppingAmmo, PlayerEvents.DroppedAmmo, PlayerEvents.SearchingPickup, PlayerEvents.SearchedPickup,
        PlayerEvents.SearchingAmmo, PlayerEvents.SearchedAmmo, PlayerEvents.SearchingArmor, PlayerEvents.SearchedArmor,
        PlayerEvents.PickingUpAmmo, PlayerEvents.PickedUpAmmo, PlayerEvents.PickingUpArmor, PlayerEvents.PickedUpArmor,
        PlayerEvents.PickingUpScp330, PlayerEvents.PickedUpScp330, PlayerEvents.TogglingRadio, PlayerEvents.ToggledRadio,
        PlayerEvents.ChangingRadioRange, PlayerEvents.ChangedRadioRange, PlayerEvents.TogglingFlashlight, PlayerEvents.ToggledFlashlight,
        PlayerEvents.TogglingWeaponFlashlight, PlayerEvents.ToggledWeaponFlashlight, PlayerEvents.ChangingAttachments,
        PlayerEvents.ChangedAttachments, PlayerEvents.DryFiringWeapon, PlayerEvents.InteractingElevator, PlayerEvents.InteractingGenerator,
        PlayerEvents.InteractedGenerator, PlayerEvents.OpeningGenerator, PlayerEvents.ClosingGenerator, PlayerEvents.ActivatingGenerator,
        PlayerEvents.DeactivatingGenerator, PlayerEvents.InteractingWarheadLever, PlayerEvents.TogglingNoclip, PlayerEvents.ToggledNoclip,
        PlayerEvents.Spawning, PlayerEvents.ReceivingLoadout, PlayerEvents.ReceivedLoadout, PlayerEvents.Kicking, PlayerEvents.Kicked,
        PlayerEvents.ReportingPlayer, PlayerEvents.ReportedPlayer, PlayerEvents.ReportingCheater, PlayerEvents.ReportedCheater,
        PlayerEvents.Banning, PlayerEvents.Banned, PlayerEvents.Muting, PlayerEvents.Muted, PlayerEvents.Unmuting, PlayerEvents.Unmuted,
        ServerEvents.LczDecontaminationStarted, ServerEvents.CassiePlayingAnnouncement, ServerEvents.CassiePlayedAnnouncement,
        Scp049Events.Attacking, Scp049Events.Attacked, Scp049Events.UsingSense, Scp049Events.UsedSense, Scp049Events.UsingDoctorsCall,
        Scp049Events.UsedDoctorsCall,
        Scp079Events.ChangingCamera, Scp079Events.ChangedCamera, Scp079Events.BlackingOutRoom, Scp079Events.BlackedOutRoom,
        Scp079Events.BlackingOutZone, Scp079Events.BlackedOutZone, Scp079Events.LockingDownRoom, Scp079Events.LockedDownRoom,
        Scp079Events.LockingDoor, Scp079Events.LockedDoor, Scp079Events.UnlockingDoor, Scp079Events.UnlockedDoor,
        Scp079Events.UsingTesla, Scp079Events.UsedTesla,
        Scp096Events.Charging, Scp096Events.Charged, Scp096Events.PryingGate, Scp096Events.PriedGate, Scp096Events.TryingNotToCry,
        Scp096Events.TriedNotToCry,
        Scp106Events.Attacking, Scp106Events.Attacked, Scp106Events.ChangingStalkMode, Scp106Events.ChangedStalkMode,
        Scp106Events.UsingHunterAtlas, Scp106Events.UsedHunterAtlas,
        Scp173Events.BreakneckSpeedChanging, Scp173Events.BreakneckSpeedChanged, Scp173Events.CreatingTantrum, Scp173Events.CreatedTantrum,
        Scp173Events.Snapping, Scp173Events.Snapped, Scp173Events.Teleporting, Scp173Events.Teleported,
        Scp939Events.Attacking, Scp939Events.Attacked, Scp939Events.CreatingAmnesticCloud, Scp939Events.CreatedAmnesticCloud,
        Scp939Events.Lunging, Scp939Events.Lunged,
        Scp3114Events.Disguising, Scp3114Events.Disguised, Scp3114Events.Revealing, Scp3114Events.Revealed, Scp3114Events.StrangleStarting,
        Scp3114Events.StrangleStarted, Scp3114Events.StartDancing, Scp3114Events.Dance,
        Scp914Events.Activating, Scp914Events.KnobChanging,
    ];

    /// <summary>Methods of the game that stand for one of these actions.</summary>
    private static readonly string[] Patchable =
        ["GeneratorBase.ServerInteract", "BanPlayer.KickUser", "BanPlayer.BanUser", "CassieAnnouncement.OnStartedPlaying",
            CorpsesExecute, "SinkholeEnvironmentalHazard.OnEnter", "EnvironmentalHazard.OnEnter"];

    private const string CorpsesExecute = "CorpsesCommand.Execute";

    public static bool IsUsed => Events.Concat(ServerQuestions.Events).Any(labEvent => labEvent.IsUsed) || Patchable.Any(HarmonyPatches.IsPatched)
        || SinkholeEnvironmentalHazard.AnyMade;

    /// <summary>What the server does by itself.</summary>
    public static bool JudgeServer(Question question)
    {
        if (ServerQuestions.Judge(question, null) is { } isAllowed)
            return isAllowed;
        if (question.Action == DecisionActions.Decontaminated)
        {
            ServerTurn.Later(ServerEvents.LczDecontaminationStarted.Invoke);
            return true;
        }
        if (question.Action == DecisionActions.CleanedCorpses)
            return TellOfCleanup(question, new ServerConsoleSender());
        if (question.Action != DecisionActions.Announcement)
            return true;
        CassieAnnouncement announcement = CassieAnnouncement.Of(question.Effect, question.Subject.ItemType);
        if (!Ask(ServerEvents.CassiePlayingAnnouncement, new(announcement)))
            return false;
        ServerTurn.Later(() =>
        {
            if (HarmonyPatches.IsPatched("CassieAnnouncement.OnStartedPlaying"))
                announcement.OnStartedPlaying();
            ServerEvents.CassiePlayedAnnouncement.Invoke(new(announcement));
        });
        return true;
    }

    private static bool TellOfCleanup(Question question, CommandSystem.ICommandSender sender)
    {
        if (!HarmonyPatches.IsPatched(CorpsesExecute))
            return true;
        string answer = question.Effect;
        string[] arguments = question.Subject.ItemType == 1 ? [$"{question.Subject.Detail}"] : [];
        ServerTurn.Later(() => CommandSystem.Commands.RemoteAdmin.Cleanup.CorpsesCommand.Tell(arguments, sender, answer));
        return true;
    }

    public static bool Judge(Question question, Player player)
    {
        if (ServerQuestions.Judge(question, player) is { } isAllowed)
            return isAllowed;
        QuestionSubject subject = question.Subject;
        if (question.Action >= DecisionActions.Scp049Attack)
            return JudgeAbility(question, player);
        switch (question.Action)
        {
            case DecisionActions.DropAmmo:
                PlayerDroppingAmmoEventArgs drop = Raise(PlayerEvents.DroppingAmmo, new(player, (ItemType)subject.ItemType, subject.Detail));
                question.Detail = drop.Amount;
                return drop.IsAllowed;
            case DecisionActions.DroppedAmmo:
                if (PickupOf(subject) is AmmoPickup box)
                    ServerTurn.Later(() => PlayerEvents.DroppedAmmo.Invoke(new(player, (ItemType)subject.ItemType, subject.Detail, box)));
                return true;
            case DecisionActions.Search:
                Pickup wanted = PickupOf(subject);
                return Ask(PlayerEvents.SearchingPickup, new(player, wanted))
                    && (wanted is not AmmoPickup ammo || Ask(PlayerEvents.SearchingAmmo, new(player, ammo)))
                    && (wanted is not BodyArmorPickup armor || Ask(PlayerEvents.SearchingArmor, new(player, armor)));
            case DecisionActions.PickUpAmmo:
                return JudgeAmmo(question, player);
            case DecisionActions.PickUpArmor:
                if (PickupOf(subject) is not BodyArmorPickup vest)
                    return true;
                Raise(PlayerEvents.SearchedPickup, new(player, vest));
                Raise(PlayerEvents.SearchedArmor, new(player, vest));
                return Ask(PlayerEvents.PickingUpArmor, new(player, vest), PlayerEvents.PickedUpArmor,
                    () => new(player, PlayerActions.ItemOf(player, subject.ItemType, subject.Serial) as BodyArmorItem));
            case DecisionActions.PickUpCandy:
                if (PickupOf(subject) is not Scp330Pickup candy)
                    return true;
                Raise(PlayerEvents.SearchedPickup, new(player, candy));
                return Ask(PlayerEvents.PickingUpScp330, new(player, candy), PlayerEvents.PickedUpScp330,
                    () => new(player, candy, player.Items.OfType<Scp330Item>().FirstOrDefault()));
            case DecisionActions.ToggleRadio:
                return PlayerActions.ItemOf(player, subject.ItemType, subject.Serial) is not RadioItem radio
                    || Ask(PlayerEvents.TogglingRadio, new(player, radio, subject.IsSet), PlayerEvents.ToggledRadio, () => new(player, radio, subject.IsSet));
            case DecisionActions.RadioRange:
                if (PlayerActions.ItemOf(player, subject.ItemType, subject.Serial) is not RadioItem tuned)
                    return true;
                PlayerChangingRadioRangeEventArgs range = new(player, tuned, (RadioRangeLevel)subject.Detail);
                return Ask(PlayerEvents.ChangingRadioRange, range, PlayerEvents.ChangedRadioRange, () => new(player, tuned, range.Range),
                    () => question.Detail = (int)range.Range);
            case DecisionActions.ToggleLight:
                if (PlayerActions.ItemOf(player, subject.ItemType, subject.Serial) is not LightItem light)
                    return true;
                PlayerTogglingFlashlightEventArgs shine = new(player, light, subject.IsSet);
                return Ask(PlayerEvents.TogglingFlashlight, shine, PlayerEvents.ToggledFlashlight, () => new(player, light, shine.NewState),
                    () => question.Detail = shine.NewState ? 1 : 0);
            case DecisionActions.ToggleWeaponLight:
                if (GunOf(player, subject) is not { } lit)
                    return true;
                PlayerTogglingWeaponFlashlightEventArgs beam = new(player, lit, subject.IsSet);
                return Ask(PlayerEvents.TogglingWeaponFlashlight, beam, PlayerEvents.ToggledWeaponFlashlight,
                    () => new(player, lit, beam.NewState), () => question.Detail = beam.NewState ? 1 : 0);
            case DecisionActions.Attachments:
                if (GunOf(player, subject) is not { } gun)
                    return true;
                uint before = unchecked((uint)subject.OldItemType);
                PlayerChangingAttachmentsEventArgs parts = new(player, gun, before, unchecked((uint)subject.Detail));
                return Ask(PlayerEvents.ChangingAttachments, parts, PlayerEvents.ChangedAttachments,
                    () => new(player, gun, before, gun.AttachmentsCode), () => question.Detail = unchecked((int)parts.NewAttachments));
            case DecisionActions.DryFire:
                return GunOf(player, subject) is not { } empty || Ask(PlayerEvents.DryFiringWeapon, new(player, empty));
            case DecisionActions.Elevator:
                return Ask(PlayerEvents.InteractingElevator, new(player, new Elevator()));
            case DecisionActions.Generator:
                return JudgeGenerator(player, subject);
            case DecisionActions.WarheadLever:
                PlayerInteractingWarheadLeverEventArgs lever = Raise(PlayerEvents.InteractingWarheadLever, new(player, subject.IsSet));
                question.Detail = lever.Enabled ? 1 : 0;
                return lever.IsAllowed;
            case DecisionActions.Scp914Knob:
                Scp914KnobSetting old = (Scp914KnobSetting)subject.OldItemType;
                var knob = Raise(Scp914Events.KnobChanging, new(player, old, (Scp914KnobSetting)subject.Detail));
                question.Detail = (int)knob.KnobSetting;
                return knob.IsAllowed;
            case DecisionActions.Scp914Start:
                return Ask(Scp914Events.Activating, new(player, (Scp914KnobSetting)subject.Detail));
            case DecisionActions.Noclip:
                return Ask(PlayerEvents.TogglingNoclip, new(player, subject.IsSet), PlayerEvents.ToggledNoclip, () => new(player, subject.IsSet));
            case DecisionActions.Spawn:
                PlayerSpawningEventArgs spawn = Raise(PlayerEvents.Spawning, new(player, PlayerRoleBase.Of((RoleTypeId)subject.ItemType),
                    subject.IsSet, At(question.Position), question.Duration));
                question.Detail = spawn.UseSpawnPoint ? 1 : 0;
                question.Position = new(spawn.SpawnLocation.x, spawn.SpawnLocation.y, spawn.SpawnLocation.z);
                question.Duration = spawn.HorizontalRotation;
                return spawn.IsAllowed;
            case DecisionActions.Loadout:
                return JudgeLoadout(question, player);
            case DecisionActions.ReportPlayer:
                if (Player.Find(subject.NetId) is not { } reported)
                    return true;
                PlayerReportingPlayerEventArgs report = new(player, reported, question.Effect);
                return Ask(PlayerEvents.ReportingPlayer, report, PlayerEvents.ReportedPlayer,
                    () => new(player, reported, report.Reason), () => question.Effect = report.Reason);
            case DecisionActions.ReportCheater:
                if (Player.Find(subject.NetId) is not { } suspect)
                    return true;
                PlayerReportingCheaterEventArgs alarm = new(player, suspect, question.Effect);
                return Ask(PlayerEvents.ReportingCheater, alarm, PlayerEvents.ReportedCheater,
                    () => new(player, suspect, alarm.Reason), () => question.Effect = alarm.Reason);
            case DecisionActions.CleanedCorpses:
                return TellOfCleanup(question, new RemoteAdmin.PlayerCommandSender(player.ReferenceHub, 0));
            case DecisionActions.Sinkhole:
                return SinkholeEnvironmentalHazard.Enters(subject.NetId, subject.ItemType == 1, At(question.Position), player.ReferenceHub);
            case DecisionActions.Kick:
            case DecisionActions.Ban:
            case DecisionActions.Mute:
                return JudgePenalty(question, player);
            default:
                return true;
        }
    }

    private static bool JudgeAmmo(Question question, Player player)
    {
        QuestionSubject subject = question.Subject;
        if (PickupOf(subject) is not AmmoPickup box)
            return true;
        Raise(PlayerEvents.SearchedPickup, new(player, box));
        Raise(PlayerEvents.SearchedAmmo, new(player, box));
        ItemType type = (ItemType)subject.ItemType;
        PlayerPickingUpAmmoEventArgs taking = new(player, type, (ushort)subject.Detail, box);
        return Ask(PlayerEvents.PickingUpAmmo, taking, PlayerEvents.PickedUpAmmo, () => new(player, type, taking.AmmoAmount, box),
            () => question.Detail = taking.AmmoAmount);
    }

    private static bool JudgeGenerator(Player player, QuestionSubject subject)
    {
        Scp079Generator machine = new(subject.NetId, default);
        Generator generator = Generator.Get(machine)!;
        GeneratorColliderId part = (GeneratorColliderId)subject.OldItemType;
        if (HarmonyPatches.IsPatched("GeneratorBase.ServerInteract")
            && !ServerCall.Runs(nameof(machine.ServerInteract), () => machine.ServerInteract(player.ReferenceHub, (byte)part)))
            return false;
        bool isAllowed = Ask(PlayerEvents.InteractingGenerator, new(player, generator, part)) && (part, subject.IsSet) switch
        {
            (GeneratorColliderId.Door, true) => Ask(PlayerEvents.OpeningGenerator, new(player, generator)),
            (GeneratorColliderId.Door, false) => Ask(PlayerEvents.ClosingGenerator, new(player, generator)),
            (_, true) => Ask(PlayerEvents.ActivatingGenerator, new(player, generator)),
            _ => Ask(PlayerEvents.DeactivatingGenerator, new(player, generator)),
        };
        return PlayerActions.Told(isAllowed, PlayerEvents.InteractedGenerator, () => new(player, generator, part));
    }

    /// <summary>The server only knows its own loadouts, so one that a plugin has changed is given by the bridge.</summary>
    private static bool JudgeLoadout(Question question, Player player)
    {
        string[] listed = question.Effect.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        List<ItemType> items = [.. listed.Where(entry => !entry.Contains(':')).Select(entry => (ItemType)int.Parse(entry))];
        Dictionary<ItemType, ushort> ammo = listed.Where(entry => entry.Contains(':')).Select(entry => entry.Split(':'))
            .ToDictionary(entry => (ItemType)int.Parse(entry[0]), entry => ushort.Parse(entry[1]));
        ItemType[] ownItems = [.. items];
        KeyValuePair<ItemType, ushort>[] ownAmmo = [.. ammo];
        bool isReset = question.Subject.IsSet;
        PlayerReceivingLoadoutEventArgs loadout = Raise(PlayerEvents.ReceivingLoadout, new(player, items, ammo, isReset));
        if (!loadout.IsAllowed)
            return false;
        bool isOwn = loadout.InventoryReset == isReset && items.SequenceEqual(ownItems)
            && ammo.Count == ownAmmo.Length && ownAmmo.All(entry => ammo.TryGetValue(entry.Key, out ushort count) && count == entry.Value);
        if (!isOwn)
            ServerTurn.Later(() => Give(player, loadout));
        ServerTurn.Later(() => PlayerEvents.ReceivedLoadout.Invoke(new(player, items, ammo, loadout.InventoryReset)));
        return isOwn;
    }

    private static void Give(Player player, PlayerReceivingLoadoutEventArgs loadout)
    {
        if (player.IsDestroyed)
            return;
        if (loadout.InventoryReset)
            player.ClearInventory();
        Dictionary<ItemType, ushort> carried = player.Ammo;
        foreach ((ItemType type, ushort count) in loadout.Ammo)
            player.SetAmmo(type, (ushort)Math.Min(carried.GetValueOrDefault(type) + count, ushort.MaxValue));
        foreach (ItemType item in loadout.Items)
            player.AddItem(item, ItemAddReason.StartingItem);
    }

    private static bool JudgePenalty(Question question, Player player)
    {
        QuestionSubject subject = question.Subject;
        Player? issuer = Player.Find(subject.NetId) ?? PlayerActions.Host;
        string reason = question.Effect, id = player.UserId;
        bool isIntercom = subject.ItemType != 0;
        CommandSender sender = issuer is { IsHost: false }
            ? new RemoteAdmin.PlayerCommandSender(issuer.ReferenceHub, 0) : new ServerConsoleSender();
        switch (question.Action)
        {
            case DecisionActions.Kick:
                if (HarmonyPatches.IsPatched("BanPlayer.KickUser")
                    && !ServerCall.Runs(nameof(BanPlayer.KickUser), () => BanPlayer.KickUser(player.ReferenceHub, sender, reason)))
                    return false;
                PlayerKickingEventArgs kick = new(player, issuer, reason);
                return Ask(PlayerEvents.Kicking, kick, PlayerEvents.Kicked, () => new(player, issuer, kick.Reason),
                    () => question.Effect = kick.Reason);
            case DecisionActions.Ban:
                if (HarmonyPatches.IsPatched("BanPlayer.BanUser")
                    && !ServerCall.Runs(nameof(BanPlayer.BanUser), () => BanPlayer.BanUser(player.ReferenceHub, sender, reason, subject.Detail)))
                    return false;
                PlayerBanningEventArgs ban = new(player, id, issuer, reason, subject.Detail);
                return Ask(PlayerEvents.Banning, ban, PlayerEvents.Banned, () => new(player, id, issuer, ban.Reason, ban.Duration),
                    () => (question.Effect, question.Detail) = (ban.Reason, (int)Math.Clamp(ban.Duration, 0, int.MaxValue)));
            default:
                return subject.IsSet
                    ? Ask(PlayerEvents.Muting, new(player, issuer, isIntercom), PlayerEvents.Muted, () => new(player, issuer, isIntercom))
                    : Ask(PlayerEvents.Unmuting, new(player, issuer, isIntercom), PlayerEvents.Unmuted, () => new(player, issuer, isIntercom));
        }
    }

    private static bool JudgeAbility(Question question, Player player)
    {
        QuestionSubject subject = question.Subject;
        Vector3 at = At(question.Position);
        Room? room = Room.At(question.Hit.VictimRoom);
        // Those with a target do nothing without one.
        Player target = Player.Find(subject.NetId) ?? player;
        switch (question.Action)
        {
            case DecisionActions.Scp049Attack:
                return Ask(Scp049Events.Attacking, new(player, target, subject.IsSet), Scp049Events.Attacked, () => new(player, target, subject.IsSet));
            case DecisionActions.Scp049Sense:
                return Ask(Scp049Events.UsingSense, new(player, target), Scp049Events.UsedSense, () => new(player, target));
            case DecisionActions.Scp049Call:
                return Ask(Scp049Events.UsingDoctorsCall, new(player), Scp049Events.UsedDoctorsCall, () => new(player));
            case DecisionActions.Scp079Camera:
                Camera camera = Camera.At(at, room);
                return Ask(Scp079Events.ChangingCamera, new(player, camera), Scp079Events.ChangedCamera, () => new(player, camera));
            case DecisionActions.Scp079BlackoutRoom:
                return Ask(Scp079Events.BlackingOutRoom, new(player, room), Scp079Events.BlackedOutRoom, () => new(player, room));
            case DecisionActions.Scp079BlackoutZone:
                FacilityZone zone = (FacilityZone)subject.Detail;
                return Ask(Scp079Events.BlackingOutZone, new(player, zone), Scp079Events.BlackedOutZone, () => new(player, zone));
            case DecisionActions.Scp079Lockdown:
                return Ask(Scp079Events.LockingDownRoom, new(player, room), Scp079Events.LockedDownRoom, () => new(player, room));
            case DecisionActions.Scp079LockDoor:
                Door locked = Door.Of(DoorVariant.Of(subject.NetId));
                return Ask(Scp079Events.LockingDoor, new(player, locked), Scp079Events.LockedDoor, () => new(player, locked));
            case DecisionActions.Scp079UnlockDoor:
                Door unlocked = Door.Of(DoorVariant.Of(subject.NetId));
                return Ask(Scp079Events.UnlockingDoor, new(player, unlocked), Scp079Events.UnlockedDoor, () => new(player, unlocked));
            case DecisionActions.Scp079Tesla:
                Tesla tesla = Tesla.At(at);
                return Ask(Scp079Events.UsingTesla, new(player, tesla), Scp079Events.UsedTesla, () => new(player, tesla));
            case DecisionActions.Scp096Charge:
                return Ask(Scp096Events.Charging, new(player), Scp096Events.Charged, () => new(player));
            case DecisionActions.Scp096PryGate:
                Gate gate = new(DoorVariant.Of(subject.NetId));
                return Ask(Scp096Events.PryingGate, new(player, gate), Scp096Events.PriedGate, () => new(player, gate));
            case DecisionActions.Scp096TryNotToCry:
                return Ask(Scp096Events.TryingNotToCry, new(player), Scp096Events.TriedNotToCry, () => new(player));
            case DecisionActions.Scp106Attack:
                return Ask(Scp106Events.Attacking, new(player, target), Scp106Events.Attacked, () => new(player, target));
            case DecisionActions.Scp106Stalk:
                return Ask(Scp106Events.ChangingStalkMode, new(player, subject.IsSet), Scp106Events.ChangedStalkMode, () => new(player, subject.IsSet));
            case DecisionActions.Scp106Atlas:
                Vector3 origin = player.Position;
                return Ask(Scp106Events.UsingHunterAtlas, new(player, at), Scp106Events.UsedHunterAtlas, () => new(player, origin));
            case DecisionActions.Scp173Breakneck:
                return Ask(Scp173Events.BreakneckSpeedChanging, new(player, subject.IsSet), Scp173Events.BreakneckSpeedChanged, () => new(player, subject.IsSet));
            case DecisionActions.Scp173Tantrum:
                return Ask(Scp173Events.CreatingTantrum, new(player), Scp173Events.CreatedTantrum, () => new(player));
            case DecisionActions.Scp173Snap:
                return Ask(Scp173Events.Snapping, new(player, target), Scp173Events.Snapped, () => new(player, target));
            case DecisionActions.Scp173Teleport:
                return Ask(Scp173Events.Teleporting, new(player, at), Scp173Events.Teleported, () => new(player, at));
            case DecisionActions.Scp939Attack:
                return Ask(Scp939Events.Attacking, new(player, target), Scp939Events.Attacked, () => new(player, target));
            case DecisionActions.Scp939Lunge:
                return Ask(Scp939Events.Lunging, new(player, Scp939LungeState.Triggered), Scp939Events.Lunged, () => new(player, Scp939LungeState.Triggered));
            case DecisionActions.Scp939Cloud:
                return Ask(Scp939Events.CreatingAmnesticCloud, new(player), Scp939Events.CreatedAmnesticCloud, () => new(player));
            case DecisionActions.Scp3114Disguise:
                return Ask(Scp3114Events.Disguising, new(player), Scp3114Events.Disguised, () => new(player));
            case DecisionActions.Scp3114Reveal:
                return Ask(Scp3114Events.Revealing, new(player, false), Scp3114Events.Revealed, () => new(player, false));
            case DecisionActions.Scp3114Strangle:
                return Ask(Scp3114Events.StrangleStarting, new(player, target), Scp3114Events.StrangleStarted, () => new(player, target));
            case DecisionActions.Scp3114Dance:
                byte dance = (byte)subject.Detail;
                return Ask(Scp3114Events.StartDancing, new(player, dance), Scp3114Events.Dance, () => new(player, dance));
            default:
                return true;
        }
    }

    private static T Raise<T>(LabEvent<T> labEvent, T args) where T : EventArgs
    {
        labEvent.Invoke(args);
        return args;
    }

    private static bool Ask<T>(LabEvent<T> labEvent, T args) where T : EventArgs, ICancellableEvent => Raise(labEvent, args).IsAllowed;

    /// <param name="labEvent">Comes before it happens.</param>
    /// <param name="args">What plugins may change.</param>
    /// <param name="happened">Comes on the next frame, when it is allowed.</param>
    /// <param name="after">What is told then.</param>
    /// <param name="answer">Takes over what plugins have changed.</param>
    private static bool Ask<T, TAfter>(LabEvent<T> labEvent, T args, LabEvent<TAfter> happened, Func<TAfter> after, Action? answer = null)
        where T : EventArgs, ICancellableEvent where TAfter : EventArgs
    {
        labEvent.Invoke(args);
        answer?.Invoke();
        return PlayerActions.Told(args.IsAllowed, happened, after);
    }

    private static Vector3 At(System.Numerics.Vector3 position) => new(position.X, position.Y, position.Z);

    private static Pickup PickupOf(in QuestionSubject subject) =>
        Pickup.Of((ItemType)subject.ItemType, subject.Serial, subject.NetId, At(subject.Position), 0);

    private static FirearmItem? GunOf(Player player, in QuestionSubject subject) =>
        PlayerActions.ItemOf(player, subject.ItemType, subject.Serial) as FirearmItem;
}
