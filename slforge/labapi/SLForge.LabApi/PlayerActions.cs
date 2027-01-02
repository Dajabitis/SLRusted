extern alias sdk;
using CustomPlayerEffects;
using Interactables.Interobjects.DoorUtils;
using InventorySystem.Items;
using InventorySystem.Items.Keycards;
using LabApi.Events.Arguments.Interfaces;
using InventorySystem.Items.Usables.Scp330;
using LabApi.Events.Arguments.PlayerEvents;
using LabApi.Events.Arguments.Scp096Events;
using LabApi.Events.Arguments.ServerEvents;
using LabApi.Events.Arguments.WarheadEvents;
using LabApi.Events.Handlers;
using LabApi.Features.Console;
using LabApi.Features.Wrappers;
using MapGeneration.Distributors;
using PlayerRoles;
using PlayerStatsSystem;
using sdk::SLForge.SDK.World;
using Door = LabApi.Features.Wrappers.Door;
using Generator = LabApi.Features.Wrappers.Generator;
using Locker = LabApi.Features.Wrappers.Locker;
using LockerChamber = LabApi.Features.Wrappers.LockerChamber;
using Room = LabApi.Features.Wrappers.Room;
using Round = LabApi.Features.Wrappers.Round;

namespace SLForge.LabApi;

/// <summary>Asks the plugins about what players do and what happens to them, and tells them who was hit.</summary>
internal sealed class PlayerActions
{
    private const int FramesBetweenPatchChecks = 60;

    private DecisionKinds _listening;
    private int _frames;

    /// <summary>Players whom a plugin lets escape in a way of its own.</summary>
    public HashSet<uint> CustomEscapes { get; } = [];

    /// <summary>Only what a plugin has a handler for waits or is recorded.</summary>
    private static DecisionKinds Wanted()
    {
        DecisionKinds wanted = DecisionKinds.None;
        void Add(bool isUsed, DecisionKinds kind) => wanted |= isUsed ? kind : DecisionKinds.None;
        Add(PlayerEvents.InteractingDoor.IsUsed, DecisionKinds.Door);
        Add(PlayerEvents.InteractingLocker.IsUsed, DecisionKinds.Locker);
        Add(PlayerEvents.UnlockingGenerator.IsUsed, DecisionKinds.Generator);
        Add(PlayerEvents.UnlockingWarheadButton.IsUsed, DecisionKinds.WarheadButton);
        Add(PlayerEvents.Escaping.IsUsed, DecisionKinds.Escape);
        Add(PlayerEvents.Hurt.IsUsed || PlayerEvents.Death.IsUsed, DecisionKinds.Hits);
        Add(HarmonyPatches.ChangesRoleEffects, DecisionKinds.RoleEffects);
        Add(PlayerEvents.Hurting.IsUsed, DecisionKinds.Hurting);
        Add(PlayerEvents.Dying.IsUsed, DecisionKinds.Dying);
        Add(PlayerEvents.UpdatingEffect.IsUsed, DecisionKinds.Effects);
        Add(PlayerEvents.FlippingCoin.IsUsed, DecisionKinds.Coin);
        Add(PlayerEvents.UsingItem.IsUsed, DecisionKinds.UseItem);
        Add(PlayerEvents.PickingUpItem.IsUsed, DecisionKinds.PickUp);
        Add(PlayerEvents.ChangingItem.IsUsed, DecisionKinds.ChangeItem);
        Add(Scp096Events.AddingTarget.IsUsed, DecisionKinds.Scp096Target);
        Add(PlayerEvents.UpdatedEffect.IsUsed, DecisionKinds.Effects);
        Add(ServerEvents.ProjectileExploding.IsUsed || ServerEvents.ProjectileExploded.IsUsed, DecisionKinds.Explode);
        Add(PlayerEvents.ChangingRole.IsUsed, DecisionKinds.ChangeRole);
        Add(PlayerEvents.DroppingItem.IsUsed, DecisionKinds.DropItem);
        Add(PlayerEvents.Cuffing.IsUsed || PlayerEvents.Cuffed.IsUsed || PlayerEvents.Uncuffing.IsUsed || PlayerEvents.Uncuffed.IsUsed, DecisionKinds.Cuff);
        Add(PlayerEvents.ShootingWeapon.IsUsed, DecisionKinds.Shoot);
        Add(PlayerEvents.ReloadingWeapon.IsUsed || PlayerEvents.UnloadingWeapon.IsUsed, DecisionKinds.Reload);
        Add(PlayerEvents.ThrowingProjectile.IsUsed, DecisionKinds.Throw);
        Add(PlayerEvents.InteractingScp330.IsUsed, DecisionKinds.Candy);
        Add(PlayerEvents.TriggeringTesla.IsUsed || PlayerEvents.TriggeredTesla.IsUsed, DecisionKinds.Tesla);
        Add(PlayerEvents.EnteringPocketDimension.IsUsed, DecisionKinds.Pocket);
        Add(WarheadEvents.Starting.IsUsed || WarheadEvents.Started.IsUsed, DecisionKinds.WarheadStart);
        Add(WarheadEvents.Stopping.IsUsed || WarheadEvents.Stopped.IsUsed, DecisionKinds.WarheadStop);
        Add(ServerEvents.WaveRespawning.IsUsed, DecisionKinds.Wave);
        Add(ServerEvents.RoundEnding.IsUsed, DecisionKinds.RoundEnd);
        Add(ActionEvents.IsUsed, DecisionKinds.Action);
        Add(ServerQuestions.HearsVoices, DecisionKinds.Voice);
        // Whether an item has been searched is only told when it is picked up.
        Add(PlayerEvents.SearchedPickup.IsUsed, DecisionKinds.PickUp);
        Add(Scp096Events.AddedTarget.IsUsed, DecisionKinds.Scp096Target);
        Add(HarmonyPatches.IsPatched("PlayerStats.DealDamage"), DecisionKinds.Hurting);
        Add(HarmonyPatches.IsPatched("PlayerStats.KillPlayer"), DecisionKinds.Dying);
        Add(HarmonyPatches.IsPatched("PlayerRoleManager.ServerSetRole"), DecisionKinds.ChangeRole);
        Add(HarmonyPatches.IsPatched("DoorVariant.ServerInteract"), DecisionKinds.Door);
        return wanted | PatchedMethods.Wanted;
    }

    public void Update()
    {
        // Plugins may patch at any time.
        if (_frames++ % FramesBetweenPatchChecks == 0)
        {
            HarmonyPatches.Refresh();
            Room.Remember();
        }
        if (InventorySystem.Inventory.IsRead || InventorySystem.InventoryExtensions.IsHeard)
            foreach (Player player in Player.List)
                player.ReferenceHub.inventory.Refresh(player.ReferenceHub);
        DecisionKinds wanted = Wanted();
        if ((wanted & Judged) != 0)
        {
            foreach (Player player in Player.List)
                player.RememberAll();
            _ = Round.State;
        }
        if (wanted != _listening && Decisions.TryListen(wanted))
            _listening = wanted;
        for (int last = 0; Decisions.TryNext(last, out PendingDecision pending); last = pending.Id)
        {
            // A failing patch must not hold up the other decisions.
            try { Decide(pending); }
            catch (Exception e)
            {
                Logger.Write("LabAPI", "ERROR", $"A plugin failed to decide about {pending.Kind}: {e}");
                Decisions.TryAnswer(pending.Id, pending.Kind != DecisionKinds.RoleEffects);
            }
        }
        while (Decisions.TryTakeHit(out HitReport hit))
            Report(hit);
    }

    /// <summary>What the server asks about at once.</summary>
    private const DecisionKinds Judged = DecisionKinds.Hurting | DecisionKinds.Dying | DecisionKinds.Effects
        | DecisionKinds.PickUp | DecisionKinds.ChangeItem | DecisionKinds.Scp096Target | DecisionKinds.Explode
        | DecisionKinds.ChangeRole | DecisionKinds.DropItem | DecisionKinds.Cuff | DecisionKinds.Shoot | DecisionKinds.Reload
        | DecisionKinds.Throw | DecisionKinds.Candy | DecisionKinds.Tesla | DecisionKinds.Pocket | DecisionKinds.WarheadStart
        | DecisionKinds.WarheadStop | DecisionKinds.Wave | DecisionKinds.RoundEnd | DecisionKinds.Action | DecisionKinds.Voice;

    public void Start()
    {
        StatusEffectBase.Changing = Judge;
        Decisions.TrySetJudge(question =>
        {
            try { Judge(question); }
            catch (Exception e)
            {
                string about = question.Kind == DecisionKinds.Action ? $"{question.Action}" : $"{question.Kind}";
                Logger.Write("LabAPI", "ERROR", $"Plugins could not be asked about {about}: {e}");
            }
        });
    }

    public void Stop()
    {
        StatusEffectBase.Changing = null;
        ServerTurn.Forget();
        Pickup.ForgetAll();
        InventorySystem.Items.Firearms.Firearm.ForgetAll();
        Decisions.TryListen(DecisionKinds.None);
        Decisions.TrySetJudge(null);
    }

    private static void Judge(Question question)
    {
        if (ServerTurn.IsSettled)
            return;
        if (question.Kind is DecisionKinds.Explode or DecisionKinds.WarheadStart or DecisionKinds.WarheadStop
            or DecisionKinds.Wave or DecisionKinds.RoundEnd
            || (question.Kind == DecisionKinds.Action && question.PlayerNetId == 0))
        {
            ServerTurn.Answer(() => question.IsAllowed = JudgeServer(question));
            return;
        }
        if (Player.Find(question.PlayerNetId) is not { } player)
            return;
        if (question.Kind == DecisionKinds.Voice)
        {
            ServerTurn.Answer(() => question.IsAllowed = ServerQuestions.JudgeVoice(question, player));
            return;
        }
        if (question.Kind == DecisionKinds.Effects)
        {
            string name = question.Effect[(question.Effect.LastIndexOf('.') + 1)..];
            if (player.TryGetEffect(name, out StatusEffectBase? effect) && effect.name == name)
                (question.IsAllowed, question.Intensity, question.Duration) = Judge(effect, question.Intensity, question.Duration);
            return;
        }

        if (question.Kind is not (DecisionKinds.Hurting or DecisionKinds.Dying))
        {
            ServerTurn.Answer(() => question.IsAllowed = Judge(question, player));
            return;
        }

        HitReport hit = question.Hit;
        Player? attacker = Player.Find(hit.AttackerNetId);
        StandardDamageHandler handler = HandlerOf(hit);
        player.KnowHealth(hit.Health);
        ServerTurn.Answer(() => question.IsAllowed = question.Kind == DecisionKinds.Hurting
            ? (!HarmonyPatches.IsPatched("PlayerStats.DealDamage")
                || ServerCall.Runs("DealDamage", () => player.ReferenceHub.playerStats.DealDamage(handler)))
                && Raise(PlayerEvents.Hurting, new PlayerHurtingEventArgs(attacker, player, handler)).IsAllowed
            : (!HarmonyPatches.IsPatched("PlayerStats.KillPlayer")
                || ServerCall.Runs("KillPlayer", () => player.ReferenceHub.playerStats.KillPlayer(handler)))
                && Raise(PlayerEvents.Dying, new PlayerDyingEventArgs(attacker, player, handler)).IsAllowed);
        question.Damage = handler.Damage;
    }

    /// <summary>What the server does, or a player who may be gone.</summary>
    private static bool JudgeServer(Question question)
    {
        if (!PatchedMethods.Allow(question, Player.Find(question.PlayerNetId)))
            return false;
        QuestionSubject subject = question.Subject;
        Player? player = Player.Find(question.PlayerNetId);
        switch (question.Kind)
        {
            case DecisionKinds.Action:
                return ActionEvents.JudgeServer(question);
            case DecisionKinds.Explode:
                TimedGrenadeProjectile grenade = GrenadeOf(subject);
                return Told(Raise(ServerEvents.ProjectileExploding, new ProjectileExplodingEventArgs(player, grenade)).IsAllowed,
                    ServerEvents.ProjectileExploded, () => new(grenade, player));
            case DecisionKinds.WarheadStart:
                player ??= Host;
                return Told(Raise(WarheadEvents.Starting, new WarheadStartingEventArgs(subject.IsSet, player)).IsAllowed,
                    WarheadEvents.Started, () => new(subject.IsSet, player));
            case DecisionKinds.WarheadStop:
                player ??= Host;
                return Told(Raise(WarheadEvents.Stopping, new WarheadStoppingEventArgs(player)).IsAllowed,
                    WarheadEvents.Stopped, () => new(player));
            case DecisionKinds.Wave:
                return Raise(ServerEvents.WaveRespawning, new WaveRespawningEventArgs(RespawnWave.Of(subject.ItemType))).IsAllowed;
            default:
                RoundEndingEventArgs ending = Raise(ServerEvents.RoundEnding, new RoundEndingEventArgs((RoundSummary.LeadingTeam)question.Winner));
                question.Winner = (int)ending.LeadingTeam;
                return ending.IsAllowed;
        }
    }

    internal static Player? Host => Player.List.FirstOrDefault(player => player.IsHost);

    /// <summary>Tells plugins afterwards that what they have been asked about has happened.</summary>
    internal static bool Told<T>(bool isAllowed, global::LabApi.Events.LabEvent<T> happened, Func<T> args) where T : EventArgs
    {
        if (isAllowed && happened.IsUsed)
            ServerTurn.Later(() => happened.Invoke(args()));
        return isAllowed;
    }

    private static bool Judge(Question question, Player player)
    {
        if (!PatchedMethods.Allow(question, player))
            return false;
        QuestionSubject subject = question.Subject;
        switch (question.Kind)
        {
            case DecisionKinds.Action:
                return ActionEvents.Judge(question, player);
            case DecisionKinds.ChangeRole:
                if (HarmonyPatches.IsPatched("PlayerRoleManager.ServerSetRole"))
                {
                    PlayerRoleManager roles = player.ReferenceHub.roleManager;
                    if (!ServerCall.Runs(nameof(roles.ServerSetRole), () => roles.ServerSetRole((RoleTypeId)question.NewRole,
                        LabApiPlugin.ReasonOf(question.Effect), (RoleSpawnFlags)question.SpawnFlags)))
                        return false;
                    (question.NewRole, question.SpawnFlags) = ((int)roles.Asked.Role, (int)roles.Asked.Flags);
                }
                PlayerChangingRoleEventArgs role = Raise(PlayerEvents.ChangingRole, new PlayerChangingRoleEventArgs(player,
                    PlayerRoleBase.Of((RoleTypeId)subject.OldItemType), (RoleTypeId)question.NewRole,
                    LabApiPlugin.ReasonOf(question.Effect), (RoleSpawnFlags)question.SpawnFlags));
                (question.NewRole, question.SpawnFlags) = ((int)role.NewRole, (int)role.SpawnFlags);
                return role.IsAllowed;
            case DecisionKinds.DropItem:
                if (ItemOf(player, subject.ItemType, subject.Serial) is not { } dropped)
                    return true;
                PlayerDroppingItemEventArgs drop = Raise(PlayerEvents.DroppingItem, new PlayerDroppingItemEventArgs(player, dropped, question.IsThrown));
                question.IsThrown = drop.Throw;
                return drop.IsAllowed;
            case DecisionKinds.Cuff:
                if (Player.Find(subject.NetId) is not { } other)
                    return true;
                return subject.IsSet
                    ? Told(Raise(PlayerEvents.Cuffing, new PlayerCuffingEventArgs(player, other)).IsAllowed, PlayerEvents.Cuffed, () => new(player, other))
                    : Told(Raise(PlayerEvents.Uncuffing, new PlayerUncuffingEventArgs(player, other)).IsAllowed, PlayerEvents.Uncuffed, () => new(player, other));
            case DecisionKinds.Shoot:
                return ItemOf(player, subject.ItemType, subject.Serial) is not FirearmItem gun
                    || Raise(PlayerEvents.ShootingWeapon, new PlayerShootingWeaponEventArgs(player, gun)).IsAllowed;
            case DecisionKinds.Reload:
                if (ItemOf(player, subject.ItemType, subject.Serial) is not FirearmItem weapon)
                    return true;
                return subject.IsSet
                    ? Raise(PlayerEvents.UnloadingWeapon, new PlayerUnloadingWeaponEventArgs(player, weapon)).IsAllowed
                    : Raise(PlayerEvents.ReloadingWeapon, new PlayerReloadingWeaponEventArgs(player, weapon)).IsAllowed;
            case DecisionKinds.Throw:
                return ItemOf(player, subject.ItemType, subject.Serial) is not ThrowableItem thrown
                    || Raise(PlayerEvents.ThrowingProjectile, new PlayerThrowingProjectileEventArgs(player, thrown, subject.IsSet)).IsAllowed;
            case DecisionKinds.Candy:
                return Raise(PlayerEvents.InteractingScp330,
                    new PlayerInteractingScp330EventArgs(player, subject.Serial, (CandyKindID)subject.Detail)).IsAllowed;
            case DecisionKinds.Tesla:
                Tesla gate = Tesla.At(At(subject));
                return Told(Raise(PlayerEvents.TriggeringTesla, new PlayerTriggeringTeslaEventArgs(player, gate)).IsAllowed,
                    PlayerEvents.TriggeredTesla, () => new(player, gate));
            case DecisionKinds.Pocket:
                return Raise(PlayerEvents.EnteringPocketDimension, new PlayerEnteringPocketDimensionEventArgs(player)).IsAllowed;
            case DecisionKinds.PickUp:
                Pickup pickup = Pickup.Of((ItemType)subject.ItemType, subject.Serial, subject.NetId, At(subject), subject.Detail);
                PlayerEvents.SearchedPickup.Invoke(new(player, pickup));
                return Raise(PlayerEvents.PickingUpItem, new PlayerPickingUpItemEventArgs(player, pickup)).IsAllowed;
            case DecisionKinds.ChangeItem:
                Item? taken = ItemOf(player, subject.ItemType, subject.Serial);
                if (taken?.Base is InventorySystem.Items.Jailbird.JailbirdItem jailbird)
                    jailbird.TotalChargesPerformed = subject.Detail;
                Item? held = ItemOf(player, subject.OldItemType, subject.OldSerial);
                return Raise(PlayerEvents.ChangingItem, new PlayerChangingItemEventArgs(player, held, taken)).IsAllowed;
            default:
                return Player.Find(subject.NetId) is not { } target
                    || Told(Raise(Scp096Events.AddingTarget, new Scp096AddingTargetEventArgs(player, target, subject.IsSet)).IsAllowed,
                        Scp096Events.AddedTarget, () => new(player, target, subject.IsSet));
        }
    }

    private static UnityEngine.Vector3 At(in QuestionSubject subject) => new(subject.Position.X, subject.Position.Y, subject.Position.Z);

    private static TimedGrenadeProjectile GrenadeOf(in QuestionSubject subject) =>
        TimedGrenadeProjectile.Of((ItemType)subject.ItemType, subject.Serial, At(subject), subject.NetId);

    /// <summary>Null for empty hands. One the player has just got is not among those known yet.</summary>
    internal static Item? ItemOf(Player player, int type, ushort serial) => serial == 0 ? null
        : player.Items.FirstOrDefault(item => item.Serial == serial) ?? player.ItemOf(type, serial);

    private static (bool IsAllowed, byte Intensity, float Duration) Judge(StatusEffectBase effect, byte intensity, float duration)
    {
        if (Player.Get(effect.Hub) is not { } player)
            return (true, intensity, duration);
        PlayerEffectUpdatingEventArgs args = new(player, effect, intensity, duration);
        ServerTurn.Answer(() => PlayerEvents.UpdatingEffect.Invoke(args));
        if (args.IsAllowed)
            effect.Known = intensity == 0 ? (byte)0 : args.Intensity;
        Told(args.IsAllowed, PlayerEvents.UpdatedEffect, () => new(player, effect, effect.Known, args.Duration));
        return (args.IsAllowed, args.Intensity, args.Duration);
    }

    private static StandardDamageHandler HandlerOf(in HitReport hit)
    {
        StandardDamageHandler handler = StandardDamageHandler.Of(hit.Kind, (byte)hit.Translation, hit.Subtype, hit.Weapon);
        handler.Hitbox = (HitboxType)hit.Hitbox;
        handler.Damage = hit.Damage;
        return handler;
    }

    private void Decide(PendingDecision pending)
    {
        if (Player.Find(pending.PlayerNetId) is not { } player)
            return;
        if (!PatchedMethods.Allow(pending, player))
        {
            Decisions.TryAnswer(pending.Id, false);
            return;
        }
        if (pending.Kind == DecisionKinds.Escape)
        {
            DecideEscape(pending, player);
            return;
        }

        if (pending.Kind == DecisionKinds.RoleEffects)
        {
            // Without an answer the server ends every effect.
            player.ReferenceHub.playerEffectsController.ChangeRole((RoleTypeId)pending.Role, (RoleTypeId)pending.EscapeRole);
            Decisions.TryAnswer(pending.Id, true);
            return;
        }

        if (pending.Kind is DecisionKinds.Coin or DecisionKinds.UseItem)
        {
            Decisions.TryAnswer(pending.Id, player.ItemOf(pending.ItemType, pending.ItemSerial) switch
            {
                CoinItem coin => Raise(PlayerEvents.FlippingCoin, new PlayerFlippingCoinEventArgs(player, coin)).IsAllowed,
                UsableItem item => Raise(PlayerEvents.UsingItem, new PlayerUsingItemEventArgs(player, item)).IsAllowed,
                _ => true,
            });
            return;
        }

        DoorPermissionsPolicy policy = new((DoorPermissionFlags)pending.RequiredPermissions, pending.RequiresAll);
        if (pending.Kind == DecisionKinds.Door && HarmonyPatches.IsPatched("DoorVariant.ServerInteract"))
        {
            DoorVariant used = DoorVariant.Of(pending.TargetNetId, policy, pending.IsOpen);
            if (!ServerCall.Runs(nameof(used.ServerInteract), () => used.ServerInteract(player.ReferenceHub, pending.ColliderId)))
            {
                Decisions.TryAnswer(pending.Id, false);
                return;
            }
        }
        IAccessEvent access = pending.Kind switch
        {
            DecisionKinds.Door => Raise(PlayerEvents.InteractingDoor, new(player,
                Door.Of(DoorVariant.Of(pending.TargetNetId, policy, pending.IsOpen)), pending.CanOpen)),
            DecisionKinds.Locker => Raise(PlayerEvents.InteractingLocker, new(player,
                Locker.Of(pending.TargetNetId, pending.IsScpPedestal), new LockerChamber(new(policy, pending.IsOpen), pending.ColliderId), pending.CanOpen)),
            DecisionKinds.Generator => Raise(PlayerEvents.UnlockingGenerator, new(player,
                Generator.Of(pending.TargetNetId), pending.CanOpen)),
            _ => Raise(PlayerEvents.UnlockingWarheadButton, new PlayerUnlockingWarheadButtonEventArgs(player, pending.CanOpen)),
        };
        // Refusing what the player may do drops it; what they may not do is refused by the game.
        bool isRefused = !access.IsAllowed || (pending.CanOpen && !access.CanOpen);
        Decisions.TryAnswer(pending.Id, !isRefused, grant: access.CanOpen && !pending.CanOpen);
        SingleUseKeycardItem.SpendUsed();
    }

    private static T Raise<T>(global::LabApi.Events.LabEvent<T> labEvent, T args) where T : EventArgs
    {
        labEvent.Invoke(args);
        return args;
    }

    private void DecideEscape(PendingDecision pending, Player player)
    {
        PlayerEscapingEventArgs args = Raise(PlayerEvents.Escaping, new(player, (RoleTypeId)pending.Role,
            (RoleTypeId)pending.EscapeRole, (Escape.EscapeScenarioType)pending.EscapeScenario));
        bool escapes = args.IsAllowed && args.EscapeScenario != Escape.EscapeScenarioType.None;
        if (!escapes || !Decisions.TryAnswer(pending.Id, true, false, (int)args.EscapeScenario, (int)args.NewRole))
        {
            Decisions.TryAnswer(pending.Id, false);
            return;
        }
        if (args.EscapeScenario == Escape.EscapeScenarioType.Custom)
            CustomEscapes.Add(pending.PlayerNetId);
    }

    private static void Report(HitReport hit)
    {
        if (Player.Find(hit.VictimNetId) is not { } victim)
            return;
        Player? attacker = Player.Find(hit.AttackerNetId);
        StandardDamageHandler handler = HandlerOf(hit);
        handler.DealtHealthDamage = hit.Health;
        handler.AbsorbedAhpDamage = hit.ArtificialHealth;
        handler.AbsorbedHumeDamage = hit.HumeShield;

        UnityEngine.Vector3 position = new(hit.VictimPosition.X, hit.VictimPosition.Y, hit.VictimPosition.Z);
        if (!hit.Killed)
        {
            PlayerEvents.Hurt.Invoke(new PlayerHurtEventArgs(attacker, victim, handler));
            return;
        }
        victim.AsTheyWere = ((RoleTypeId)hit.VictimRole, position, Room.At(hit.VictimRoom));
        PlayerEvents.Hurt.Invoke(new PlayerHurtEventArgs(attacker, victim, handler));
        victim.AsTheyWere = null;
        PlayerEvents.Death.Invoke(new PlayerDeathEventArgs(attacker, victim, handler, (RoleTypeId)hit.VictimRole, position));
    }
}
