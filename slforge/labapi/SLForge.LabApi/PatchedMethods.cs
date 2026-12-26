extern alias sdk;
using Interactables.Interobjects;
using InventorySystem;
using InventorySystem.Disarming;
using InventorySystem.Items;
using InventorySystem.Items.Coin;
using InventorySystem.Items.Firearms.Attachments;
using InventorySystem.Items.Firearms.Modules;
using InventorySystem.Items.Pickups;
using InventorySystem.Items.ThrowableProjectiles;
using InventorySystem.Items.ToggleableLights;
using InventorySystem.Items.Usables;
using InventorySystem.Searching;
using LabApi.Features.Wrappers;
using MapGeneration.Distributors;
using Mirror;
using PlayerRoles;
using PlayerRoles.FirstPersonControl.NetworkMessages;
using PlayerRoles.FirstPersonControl.Spawnpoints;
using PlayerRoles.PlayableScps.Scp049;
using PlayerRoles.PlayableScps.Scp079;
using PlayerRoles.PlayableScps.Scp079.Cameras;
using PlayerRoles.PlayableScps.Scp096;
using PlayerRoles.PlayableScps.Scp106;
using PlayerRoles.PlayableScps.Scp173;
using PlayerRoles.PlayableScps.Scp3114;
using PlayerRoles.PlayableScps.Scp939;
using PlayerRoles.Subroutines;
using Respawning.Waves;
using Scp914;
using sdk::SLForge.SDK.World;
using WaveKind = sdk::SLForge.SDK.Events.WaveKind;
using Firearm = InventorySystem.Items.Firearms.Firearm;
using RadioCommand = InventorySystem.Items.Radio.RadioMessages.RadioCommand;
using Locker = MapGeneration.Distributors.Locker;
using ThrowableItem = InventorySystem.Items.ThrowableProjectiles.ThrowableItem;
using RadioItem = InventorySystem.Items.Radio.RadioItem;

namespace SLForge.LabApi;

/// <summary>
/// Which method of the game stands for what the server asks about. When a plugin has patched one, it is called before
/// the event is raised, and a patch that keeps it from running stops what it stands for. The methods where a patch can
/// also change something are called by <see cref="PlayerActions"/> and <see cref="ActionEvents"/> themselves.
/// </summary>
internal static class PatchedMethods
{
    /// <summary>What is asked about, whether the server waits for the answer or not.</summary>
    private readonly record struct Asked(DecisionKinds Kind, DecisionActions Action, Player? Player, uint NetId, int ItemType,
        ushort Serial, int OldItemType, int Detail, bool IsSet, string Text, float Damage, UnityEngine.Vector3 Position)
    {
        public ReferenceHub Hub => Player!.ReferenceHub;
        /// <summary>Somebody else, or the player when they are gone.</summary>
        public ReferenceHub Target => (Player.Find(NetId) ?? Player!).ReferenceHub;
        public ItemBase? Item => PlayerActions.ItemOf(Player!, ItemType, Serial)?.Base;
        public Pickup Found => global::LabApi.Features.Wrappers.Pickup.Of((ItemType)ItemType, Serial, NetId, Position, Detail);
        public ItemPickupBase Pickup => Found.Base;
    }

    /// <param name="Name">As in <see cref="HarmonyPatches.IsPatched"/>.</param>
    /// <param name="Call">What the method returns, true for one that returns nothing.</param>
    private sealed record Route(DecisionKinds Kind, DecisionActions Action, string Name, string Method, Func<Asked, bool> Call)
    {
        public Func<Asked, bool> Applies { get; init; } = _ => true;
        /// <summary>The method only says whether something may go on, so a patch may answer instead of it.</summary>
        public bool IsCheck { get; init; }
        public Route ForItem() => this with { Applies = asked => asked.Item is not null };
    }

    private static readonly NetworkReader Nothing = new();
    private static readonly AlphaWarheadNukesitePanel Lever = new();
    private static readonly CheaterReport Reports = new();
    private static readonly Scp914Controller Scp914 = new();
    private static readonly Scp330Interobject Bowl = new();
    private static readonly UsedElevator Elevator = new();

    /// <summary>In the order in which the game calls those for one action.</summary>
    private static readonly Route[] Routes =
    [
        // Items
        Of<Coin>(DecisionKinds.Coin, nameof(Coin.ServerProcessCmd), a => a.Item!.As(new Coin()).ServerProcessCmd(Nothing)).ForItem(),
        Of(typeof(UsableItemsController), DecisionKinds.UseItem, nameof(UsableItemsController.ServerReceivedStatus), a =>
            UsableItemsController.ServerReceivedStatus(a.Hub.connectionToClient, new(StatusMessage.StatusType.Start, a.Serial))),
        Of<Inventory>(DecisionKinds.DropItem, nameof(Inventory.ServerDropItem), a => a.Hub.inventory.With(a.Item).ServerDropItem(a.Serial, a.IsSet)),
        Of<Inventory>(DecisionKinds.ChangeItem, nameof(Inventory.ServerSelectItem), a => a.Hub.inventory.With(a.Item).ServerSelectItem(a.Serial)),
        OfSearch<ItemSearchCompletor>((hub, pickup) => new(hub, pickup), a => a.Found is not (AmmoPickup or BodyArmorPickup or Scp330Pickup)),
        OfSearch<AmmoSearchCompletor>((hub, pickup) => new(hub, pickup), a => a.Found is AmmoPickup),
        OfSearch<ArmorSearchCompletor>((hub, pickup) => new(hub, pickup), a => a.Found is BodyArmorPickup),
        OfSearch<PickupSearchCompletor>((hub, pickup) => new AnySearchCompletor(hub, pickup), _ => true),
        Of<ItemSearchCompletor>(DecisionKinds.PickUp, nameof(ItemSearchCompletor.Complete), a => new ItemSearchCompletor(a.Hub, a.Pickup).Complete()),
        Of<AmmoSearchCompletor>(DecisionActions.PickUpAmmo, nameof(AmmoSearchCompletor.Complete), a => new AmmoSearchCompletor(a.Hub, a.Pickup).Complete()),
        Of<ArmorSearchCompletor>(DecisionActions.PickUpArmor, nameof(ArmorSearchCompletor.Complete), a => new ArmorSearchCompletor(a.Hub, a.Pickup).Complete()),
        Of<Scp330SearchCompletor>(DecisionActions.PickUpCandy, nameof(Scp330SearchCompletor.Complete), a => new Scp330SearchCompletor(a.Hub, a.Pickup).Complete()),
        Of(typeof(InventoryItemProvider), DecisionActions.Loadout, nameof(InventoryItemProvider.ServerGrantLoadout), a =>
            InventoryItemProvider.ServerGrantLoadout(a.Hub, (RoleTypeId)a.ItemType, a.IsSet)),
        Of(typeof(InventoryExtensions), DecisionActions.DropAmmo, nameof(InventoryExtensions.ServerDropAmmo), a =>
            a.Hub.inventory.ServerDropAmmo((ItemType)a.ItemType, (ushort)a.Detail)),
        Of<ThrowableItem>(DecisionKinds.Throw, nameof(ThrowableItem.ServerProcessThrowConfirmation), a =>
            a.Item!.As(new ThrowableItem()).ServerProcessThrowConfirmation(a.IsSet, a.Player!.Position, a.Player.Rotation, default)).ForItem(),
        Of<TimeGrenade>(DecisionKinds.Explode, nameof(TimeGrenade.ServerFuseEnd), a =>
            TimedGrenadeProjectile.Of((ItemType)a.ItemType, a.Serial, default, a.NetId).Base.ServerFuseEnd()),
        Of<Scp330Interobject>(DecisionKinds.Candy, nameof(Scp330Interobject.ServerInteract), a => Bowl.ServerInteract(a.Hub, 0)),
        Of<RadioItem>(DecisionActions.ToggleRadio, nameof(RadioItem.ServerProcessCmd), a =>
            ((RadioItem)a.Item!).ServerProcessCmd(a.IsSet ? RadioCommand.Enable : RadioCommand.Disable)).ForItem(),
        Of<RadioItem>(DecisionActions.RadioRange, nameof(RadioItem.ServerProcessCmd), a => ((RadioItem)a.Item!).ServerProcessCmd(RadioCommand.ChangeRange)).ForItem(),
        Of(typeof(FlashlightNetworkHandler), DecisionActions.ToggleLight, nameof(FlashlightNetworkHandler.ServerProcessMessage), a =>
            FlashlightNetworkHandler.ServerProcessMessage(a.Hub.connectionToClient, new(a.Serial, a.IsSet))),

        // Weapons
        OfGun<AutomaticActionModule>(DecisionKinds.Shoot, "ServerProcessCmd", gun => new(gun), module => module.ServerProcessCmd(Nothing)),
        OfGun<AutomaticActionModule>(DecisionKinds.Shoot, nameof(AutomaticActionModule.UpdateServer), gun => new(gun), module => module.UpdateServer()),
        OfGun<AutomaticActionModule>(DecisionKinds.Shoot, nameof(AutomaticActionModule.ServerShoot), gun => new(gun), module => module.ServerShoot(null)),
        OfGun<PumpActionModule>(DecisionKinds.Shoot, "ServerProcessCmd", gun => new(gun), module => module.ServerProcessCmd(Nothing)),
        OfGun<PumpActionModule>(DecisionKinds.Shoot, nameof(PumpActionModule.UpdateServer), gun => new(gun), module => module.UpdateServer()),
        OfGun<DoubleActionModule>(DecisionKinds.Shoot, "ServerProcessCmd", gun => new(gun), module => module.ServerProcessCmd(Nothing)),
        OfGun<DoubleActionModule>(DecisionKinds.Shoot, nameof(DoubleActionModule.FireLive), gun => new(gun), module => module.FireLive(new(), Nothing)),
        OfGun<DisruptorActionModule>(DecisionKinds.Shoot, "ServerProcessCmd", gun => new(gun), module => module.ServerProcessCmd(Nothing)),
        OfGun<DisruptorActionModule>(DecisionKinds.Shoot, nameof(DisruptorActionModule.ServerProcessStartCmd), gun => new(gun), module => module.ServerProcessStartCmd(false)),
        OfGun<DoubleActionModule>(DecisionActions.DryFire, nameof(DoubleActionModule.FireDry), gun => new(gun), module => module.FireDry()),
        OfGun<AutomaticActionModule>(DecisionActions.DryFire, nameof(AutomaticActionModule.UpdateServer), gun => new(gun), module => module.UpdateServer()),
        Of(typeof(AnimatorReloaderModuleBase), DecisionKinds.Reload, "ServerProcessCmd", a =>
            new ReloaderModule((Firearm)a.Item!).ServerProcessCmd(Nothing)).ForItem(),
        Of<FlashlightAttachment>(DecisionActions.ToggleWeaponLight, nameof(FlashlightAttachment.ServerProcessCmd), a =>
            new FlashlightAttachment((Firearm)a.Item!).ServerProcessCmd(Nothing)).ForItem(),
        Of(typeof(AttachmentsServerHandler), DecisionActions.Attachments, nameof(AttachmentsServerHandler.ServerReceiveChangeRequest), a =>
            AttachmentsServerHandler.ServerReceiveChangeRequest(a.Hub.connectionToClient, new(a.Serial, unchecked((uint)a.Detail)))),

        // Players
        Of(typeof(DisarmingHandlers), DecisionKinds.Cuff, nameof(DisarmingHandlers.ServerProcessDisarmMessage), a =>
            DisarmingHandlers.ServerProcessDisarmMessage(a.Hub.connectionToClient, new(a.Target, a.IsSet))),
        Of<FpcNoclipToggleMessage>(DecisionActions.Noclip, nameof(FpcNoclipToggleMessage.ProcessMessage), a =>
            new FpcNoclipToggleMessage().ProcessMessage(a.Hub.connectionToClient)),
        Of(typeof(RoleSpawnpointManager), DecisionActions.Spawn, nameof(RoleSpawnpointManager.SetPosition), a =>
            RoleSpawnpointManager.SetPosition(a.Hub, PlayerRoleBase.Of((RoleTypeId)a.ItemType, a.Hub))),
        Of(typeof(Escape), DecisionKinds.Escape, nameof(Escape.ServerHandlePlayer), a => Escape.ServerHandlePlayer(a.Hub)),
        Of<CheaterReport>(DecisionActions.ReportPlayer, nameof(CheaterReport.UserCode_CmdReport__UInt32__String__Byte_005B_005D__Boolean), a =>
            Reports.UserCode_CmdReport__UInt32__String__Byte_005B_005D__Boolean(a.NetId, a.Text, [], false)),
        Of<CheaterReport>(DecisionActions.ReportCheater, nameof(CheaterReport.UserCode_CmdReport__UInt32__String__Byte_005B_005D__Boolean), a =>
            Reports.UserCode_CmdReport__UInt32__String__Byte_005B_005D__Boolean(a.NetId, a.Text, [], true)),

        // Facility
        Of<Locker>(DecisionKinds.Locker, nameof(Locker.ServerInteract), a => new Locker().ServerInteract(a.Hub, (byte)a.Detail)),
        Of(typeof(ElevatorChamber), DecisionActions.Elevator, nameof(ElevatorChamber.ServerInteract), a => Elevator.ServerInteract(a.Hub, 0)),
        Of<Scp914Controller>(DecisionActions.Scp914Knob, nameof(Scp914Controller.ServerInteract), a => Scp914.ServerInteract(a.Hub, (byte)Scp914InteractCode.ChangeMode)),
        Of<Scp914Controller>(DecisionActions.Scp914Start, nameof(Scp914Controller.ServerInteract), a => Scp914.ServerInteract(a.Hub, (byte)Scp914InteractCode.Activate)),
        Of<AlphaWarheadActivationPanel>(DecisionKinds.WarheadButton, nameof(AlphaWarheadActivationPanel.ServerInteract), a =>
            AlphaWarheadActivationPanel.Instance.ServerInteract(a.Hub, (byte)a.Detail)),
        Of<AlphaWarheadActivationPanel>(DecisionKinds.WarheadButton, nameof(AlphaWarheadActivationPanel.ServerInteractKeycard), a =>
            AlphaWarheadActivationPanel.Instance.ServerInteractKeycard(a.Hub)),
        Of<AlphaWarheadNukesitePanel>(DecisionActions.WarheadLever, nameof(AlphaWarheadNukesitePanel.ServerInteract), a => Lever.ServerInteract(a.Hub, 0)),
        Of<AlphaWarheadController>(DecisionKinds.WarheadStart, nameof(AlphaWarheadController.StartDetonation), a =>
            AlphaWarheadController.Singleton.StartDetonation(a.IsSet, false, a.Player?.ReferenceHub)),
        Of<AlphaWarheadController>(DecisionKinds.WarheadStop, nameof(AlphaWarheadController.CancelDetonation), a =>
            AlphaWarheadController.Singleton.CancelDetonation(a.Player?.ReferenceHub)),
        Of(typeof(WaveSpawner), DecisionKinds.Wave, nameof(WaveSpawner.SpawnWave), a =>
            WaveSpawner.SpawnWave(new AnnouncedWave((WaveKind)a.ItemType is WaveKind.Ntf or WaveKind.NtfMini ? Faction.FoundationStaff : Faction.FoundationEnemy))),

        // SCPs
        OfAbility(DecisionActions.Scp049Attack, hub => new Scp049AttackAbility(hub)),
        OfAbility(DecisionActions.Scp049Sense, hub => new Scp049SenseAbility(hub)),
        OfAbility(DecisionActions.Scp049Call, hub => new Scp049CallAbility(hub)),
        OfAbility(DecisionActions.Scp079Camera, hub => new Scp079CurrentCameraSync(hub)),
        OfAbility(DecisionActions.Scp079BlackoutRoom, hub => new Scp079BlackoutRoomAbility(hub)),
        OfAbility(DecisionActions.Scp079BlackoutZone, hub => new Scp079BlackoutZoneAbility(hub)),
        OfAbility(DecisionActions.Scp079Lockdown, hub => new Scp079LockdownRoomAbility(hub)),
        OfAbility(DecisionActions.Scp079LockDoor, hub => new Scp079DoorLockChanger(hub)),
        Of<Scp079DoorLockChanger>(DecisionActions.Scp079UnlockDoor, nameof(Scp079DoorLockChanger.ServerUnlock), a => new Scp079DoorLockChanger(a.Hub).ServerUnlock()),
        OfAbility(DecisionActions.Scp079Tesla, hub => new Scp079TeslaAbility(hub)),
        Of<Scp096TargetsTracker>(DecisionKinds.Scp096Target, nameof(Scp096TargetsTracker.AddTarget), a => new Scp096TargetsTracker(a.Hub).AddTarget(a.Target, a.IsSet)),
        OfAbility(DecisionActions.Scp096Charge, hub => new Scp096ChargeAbility(hub)),
        OfAbility(DecisionActions.Scp096PryGate, hub => new Scp096PrygateAbility(hub)),
        Of<PryableDoor>(DecisionActions.Scp096PryGate, nameof(PryableDoor.TryPryGate), a => new PryableDoor(a.NetId).TryPryGate(a.Hub)),
        OfAbility(DecisionActions.Scp096TryNotToCry, hub => new Scp096TryNotToCryAbility(hub)),
        OfAbility(DecisionActions.Scp106Attack, hub => new Scp106Attack(hub)),
        Of<Scp106Attack>(DecisionActions.Scp106Attack, nameof(Scp106Attack.ServerShoot), a => new Scp106Attack(a.Hub).ServerShoot()),
        OfAbility(DecisionActions.Scp106Stalk, hub => new Scp106StalkAbility(hub)),
        Of<Scp106StalkAbility>(DecisionActions.Scp106Stalk, nameof(Scp106StalkAbility.ServerSetStalk), a => new Scp106StalkAbility(a.Hub).ServerSetStalk(a.IsSet)),
        OfAbility(DecisionActions.Scp106Atlas, hub => new Scp106HuntersAtlasAbility(hub)),
        OfAbility(DecisionActions.Scp173Breakneck, hub => new Scp173BreakneckSpeedsAbility(hub)),
        OfAbility(DecisionActions.Scp173Tantrum, hub => new Scp173TantrumAbility(hub)),
        OfAbility(DecisionActions.Scp173Snap, hub => new Scp173SnapAbility(hub)),
        OfAbility(DecisionActions.Scp173Teleport, hub => new Scp173TeleportAbility(hub)),
        Of<Scp173TeleportAbility>(DecisionActions.Scp173Teleport, nameof(Scp173TeleportAbility.TryBlink), a => new Scp173TeleportAbility(a.Hub).TryBlink(0)),
        Of<Scp939ClawAbility>(DecisionActions.Scp939Attack, nameof(Scp939ClawAbility.DamagePlayer), a => new Scp939ClawAbility(a.Hub).DamagePlayer(a.Target, a.Damage)),
        OfAbility(DecisionActions.Scp939Lunge, hub => new Scp939LungeAbility(hub)),
        OfAbility(DecisionActions.Scp939Cloud, hub => new Scp939AmnesticCloudAbility(hub)),
        OfAbility(DecisionActions.Scp3114Disguise, hub => new Scp3114Disguise(hub)),
        OfAbility(DecisionActions.Scp3114Reveal, hub => new Scp3114Reveal(hub)),
        OfAbility(DecisionActions.Scp3114Strangle, hub => new Scp3114Strangle(hub)),
        OfAbility(DecisionActions.Scp3114Dance, hub => new Scp3114Dance(hub)),
    ];

    /// <summary>Those that something patches now.</summary>
    private static Route[] _patched = [];

    /// <summary>What the server has to ask about for the patches.</summary>
    public static DecisionKinds Wanted { get; private set; }

    /// <summary>After <see cref="HarmonyPatches.Refresh"/>.</summary>
    public static void Refresh()
    {
        _patched = [.. Routes.Where(route => HarmonyPatches.IsPatched(route.Name))];
        Wanted = _patched.Aggregate(DecisionKinds.None, (kinds, route) => kinds | route.Kind);
    }

    public static bool Allow(Question question, Player? player)
    {
        if (_patched.Length == 0)
            return true;
        QuestionSubject subject = question.Subject;
        bool isSet = question.Kind == DecisionKinds.DropItem ? question.IsThrown : subject.IsSet;
        return Allow(new(question.Kind, question.Action, player, subject.NetId, subject.ItemType, subject.Serial, subject.OldItemType,
            subject.Detail, isSet, question.Effect, question.Damage,
            new(subject.Position.X, subject.Position.Y, subject.Position.Z)));
    }

    public static bool Allow(in PendingDecision pending, Player player) => _patched.Length == 0
        || Allow(new(pending.Kind, DecisionActions.None, player, pending.TargetNetId, pending.ItemType, pending.ItemSerial, -1,
            pending.ColliderId, false, "", 0, default));

    private static bool Allow(Asked asked)
    {
        foreach (Route route in _patched)
        {
            if (route.Kind != asked.Kind || route.Action != asked.Action || !route.Applies(asked))
                continue;
            bool result = false;
            bool ran = ServerCall.Runs(route.Method, () => result = route.Call(asked));
            if (!result || !(ran || route.IsCheck))
                return false;
        }
        return true;
    }

    private static Route Of<T>(DecisionKinds kind, string method, Action<Asked> call) => Of(typeof(T), kind, method, call);
    private static Route Of<T>(DecisionKinds kind, string method, Func<Asked, bool> call) => Of(typeof(T), kind, method, call);
    private static Route Of<T>(DecisionActions action, string method, Action<Asked> call) => Of(typeof(T), action, method, call);
    private static Route Of<T>(DecisionActions action, string method, Func<Asked, bool> call) => Of(typeof(T), action, method, call);

    private static Route Of(Type type, DecisionKinds kind, string method, Action<Asked> call) => Of(type, kind, method, Always(call));
    private static Route Of(Type type, DecisionActions action, string method, Action<Asked> call) => Of(type, action, method, Always(call));
    private static Route Of(Type type, DecisionKinds kind, string method, Func<Asked, bool> call) =>
        new(kind, DecisionActions.None, $"{type.Name}.{method}", method, call);
    private static Route Of(Type type, DecisionActions action, string method, Func<Asked, bool> call) =>
        new(DecisionKinds.Action, action, $"{type.Name}.{method}", method, call);

    private static Func<Asked, bool> Always(Action<Asked> call) => asked =>
    {
        call(asked);
        return true;
    };

    private static Route OfAbility<T>(DecisionActions action, Func<ReferenceHub, T> make) where T : SubroutineBase =>
        Of<T>(action, nameof(SubroutineBase.ServerProcessCmd), asked => make(asked.Hub).ServerProcessCmd(Nothing));

    private static Route OfSearch<T>(Func<ReferenceHub, ItemPickupBase, T> make, Func<Asked, bool> applies) where T : PickupSearchCompletor =>
        Of(typeof(T), DecisionActions.Search, nameof(PickupSearchCompletor.ValidateStart), asked => make(asked.Hub, asked.Pickup).ValidateStart())
            with { Applies = applies, IsCheck = true };

    private static Route OfGun<T>(DecisionKinds kind, string method, Func<Firearm, T> make, Action<T> call) where T : ModuleBase =>
        Of<T>(kind, method, asked => call(make((Firearm)asked.Item!))) with { Applies = Fires<T> };
    private static Route OfGun<T>(DecisionActions action, string method, Func<Firearm, T> make, Action<T> call) where T : ModuleBase =>
        Of<T>(action, method, asked => call(make((Firearm)asked.Item!))) with { Applies = Fires<T> };

    /// <summary>Whether a gun shoots with this module.</summary>
    private static bool Fires<T>(Asked asked) => asked.Item is Firearm gun && typeof(T) == gun.ItemTypeId switch
    {
        ItemType.GunRevolver => typeof(DoubleActionModule),
        ItemType.GunShotgun => typeof(PumpActionModule),
        ItemType.ParticleDisruptor => typeof(DisruptorActionModule),
        _ => typeof(AutomaticActionModule),
    };
}
