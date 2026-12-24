extern alias sdk;
using CustomPlayerEffects;
using Interactables.Interobjects.DoorUtils;
using InventorySystem.Items;
using InventorySystem.Items.Jailbird;
using InventorySystem.Items.Keycards;
using LabApi.Events.Arguments.Interfaces;
using LabApi.Events.Arguments.PlayerEvents;
using LabApi.Events.Arguments.Scp096Events;
using LabApi.Events.Arguments.ServerEvents;
using LabApi.Events.Handlers;
using LabApi.Features.Console;
using LabApi.Features.Wrappers;
using MapGeneration.Distributors;
using PlayerRoles;
using PlayerStatsSystem;
using sdk::SLForge.SDK.World;
using Door = LabApi.Features.Wrappers.Door;
using Generator = LabApi.Features.Wrappers.Generator;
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
        Add(ServerEvents.ProjectileExploding.IsUsed, DecisionKinds.Explode);
        return wanted;
    }

    public void Update()
    {
        // Plugins may patch at any time.
        if (_frames++ % FramesBetweenPatchChecks == 0)
            HarmonyPatches.Refresh();
        if (InventorySystem.Inventory.IsRead)
            foreach (Player player in Player.List)
                player.ReferenceHub.inventory.Refresh(player.ReferenceHub.Player);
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
        | DecisionKinds.PickUp | DecisionKinds.ChangeItem | DecisionKinds.Scp096Target | DecisionKinds.Explode;

    public void Start()
    {
        StatusEffectBase.Changing = Judge;
        Decisions.TrySetJudge(Judge);
    }

    public void Stop()
    {
        StatusEffectBase.Changing = null;
        ServerTurn.Forget();
        Decisions.TryListen(DecisionKinds.None);
        Decisions.TrySetJudge(null);
    }

    private static void Judge(Question question)
    {
        if (ServerTurn.IsSettled)
            return;
        if (question.Kind == DecisionKinds.Explode)
        {
            ServerTurn.Answer(() => question.IsAllowed = Raise(ServerEvents.ProjectileExploding, new ProjectileExplodingEventArgs(
                Player.Find(question.PlayerNetId), GrenadeOf(question.Subject))).IsAllowed);
            return;
        }
        if (Player.Find(question.PlayerNetId) is not { } player)
            return;
        if (question.Kind is DecisionKinds.PickUp or DecisionKinds.ChangeItem or DecisionKinds.Scp096Target)
        {
            ServerTurn.Answer(() => question.IsAllowed = Judge(question.Kind, player, question.Subject));
            return;
        }
        if (question.Kind == DecisionKinds.Effects)
        {
            string name = question.Effect[(question.Effect.LastIndexOf('.') + 1)..];
            if (player.TryGetEffect(name, out StatusEffectBase? effect) && effect.name == name)
                (question.IsAllowed, question.Intensity, question.Duration) = Judge(effect, question.Intensity, question.Duration);
            return;
        }

        HitReport hit = question.Hit;
        Player? attacker = Player.Find(hit.AttackerNetId);
        StandardDamageHandler handler = HandlerOf(hit);
        player.KnowHealth(hit.Health);
        ServerTurn.Answer(() => question.IsAllowed = question.Kind == DecisionKinds.Hurting
            ? Raise(PlayerEvents.Hurting, new PlayerHurtingEventArgs(attacker, player, handler)).IsAllowed
            : Raise(PlayerEvents.Dying, new PlayerDyingEventArgs(attacker, player, handler)).IsAllowed);
        question.Damage = handler.Damage;
    }

    private static bool Judge(DecisionKinds kind, Player player, QuestionSubject subject)
    {
        switch (kind)
        {
            case DecisionKinds.PickUp:
                Pickup pickup = Pickup.Of((ItemType)subject.ItemType, subject.Serial, subject.NetId, At(subject), subject.JailbirdCharges);
                return Raise(PlayerEvents.PickingUpItem, new PlayerPickingUpItemEventArgs(player, pickup)).IsAllowed;
            case DecisionKinds.ChangeItem:
                Item? taken = ItemOf(player, subject.ItemType, subject.Serial);
                if (taken?.Base is JailbirdItem jailbird)
                    jailbird.TotalChargesPerformed = subject.JailbirdCharges;
                Item? held = ItemOf(player, subject.OldItemType, subject.OldSerial);
                return Raise(PlayerEvents.ChangingItem, new PlayerChangingItemEventArgs(player, held, taken)).IsAllowed;
            default:
                return Player.Find(subject.NetId) is not { } target
                    || Raise(Scp096Events.AddingTarget, new Scp096AddingTargetEventArgs(player, target, subject.WasLooking)).IsAllowed;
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
        IAccessEvent access = pending.Kind switch
        {
            DecisionKinds.Door => Raise(PlayerEvents.InteractingDoor, new(player,
                new Door(new DoorVariant(pending.TargetNetId, policy, pending.IsOpen)), pending.CanOpen)),
            DecisionKinds.Locker => Raise(PlayerEvents.InteractingLocker, new(player,
                pending.IsScpPedestal ? new PedestalLocker() : new Locker(), new LockerChamber(new(policy, pending.IsOpen), pending.ColliderId), pending.CanOpen)),
            DecisionKinds.Generator => Raise(PlayerEvents.UnlockingGenerator, new(player,
                new Generator(new GeneratorBase(pending.TargetNetId, policy)), pending.CanOpen)),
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
