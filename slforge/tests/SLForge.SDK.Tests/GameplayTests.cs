using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.SDK;
using SLForge.SDK.Exceptions;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Effects;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Native;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

// Synthetic unmanaged callbacks test marshaling and facade semantics, not game parity.
internal static unsafe partial class Program
{
    static int lastRole, lastFlags;
    static int medkitsGiven;
    static int inventorySelectCalls;
    static string? lastBroadcastText;
    static int lastBroadcastDuration;
    static uint lastBroadcastFlags;
    static byte effectValue;
    static bool doorOpen, roundLocked;
    static ulong roomWorld = 42;
    static EntityHandle DoorHandle => new(90, 123);
    static RoomStateNative RoomRow => new() { WorldId = roomWorld, Index = 1, Name = 2, Zone = 4, HasLight = 1, PositionX = 7 };

    static void GameplayTests()
    {
        Check(!default(Item).Exists && !default(Item).IsCurrent && !default(Item).TryDrop(), "unassigned item needs no capability");
        Check(!default(Firearm).TryRead(out _) && !default(Firearm).TrySetAttachments(1, out var absentCode)
            && absentCode == 0, "unassigned firearm needs no capability");
        Check(sizeof(GameplayApiNative) == 168 * IntPtr.Size, "gameplay table layout");
        Check(sizeof(FirearmStateNative) == 32 && sizeof(PickupStateNative) == 52 &&
              sizeof(RoomStateNative) == 40 && sizeof(DoorStateNative) == 44 &&
              sizeof(RoundStateNative) == 24 && sizeof(WaveStateNative) == 24 &&
              sizeof(ToyStateNative) == 48 && sizeof(WarheadStateNative) == 32 &&
              sizeof(CombatStatsNative) == 16, "gameplay data layouts");
        Check(!SlForgeGame.HasGameplayApiV1, "legacy host capability");
        Expect<NotSupportedException>(() => _ = Round.State);
        int beforeCaptureWithoutCapability = nativeCalls;
        Expect<NotSupportedException>(() => _ = Map.Capture());
        Check(nativeCalls == beforeCaptureWithoutCapability, "map capture fails closed before any host call without GameplayApiV1");
        Expect<ArgumentException>(() => SlForgeGame.SetGameplayApi(default));
        WorldSpawnCapabilityTests();
        SetGameplayTable();
        SlForgeGame.SetPlayerApi(PlayerTable());
        CheckGameplayApi();
    }

    static void SetGameplayTable() => SlForgeGame.SetGameplayApi(GameplayTable());

    static GameplayApiNative GameplayTable() =>
        new()
        {
            SetRole = &GRole, AddHealth = &GHeal, Kill = &GKill, GiveItem = &GGive,
            SelectItem = &GSelect, RemoveFirstItem = &GRemove, Strip = &GSimple,
            EffectIntensity = &GEffectRead, SetEffect = &GEffectSet, ClearEffects = &GClear,
            Firearm = &GFirearm, Pickups = &GPickups, Rooms = &GRooms, CurrentRoom = &GCurrentRoom,
            RoomBlackout = &GBlackout, Doors = &GDoors, SetDoorOpen = &GDoorOpen,
            Round = &GRound, RoundLock = &GRoundLock, ForceStart = &GStart, Waves = &GWaves,
            ForceWave = &GWave, Toys = &GToys, Warhead = &GWarhead, CombatStats = &GCombat,
            Broadcast = &GBroadcast, TargetBroadcast = &GBroadcastTarget,
            Damage = &GDamage, Raycast = &GRaycast,
            Hitboxes = &GHitboxes, CenterOfMass = &GCenterOfMass, RaycastPlayers = &GRaycastPlayers,
            WarheadStart = &GSimple0, WarheadCancel = &GSimple0, WarheadForceTime = &GWarheadForce,
            WarheadSetLocked = &GSimpleFlag, WarheadSetEnabled = &GSimpleFlag,
            ElevatorSend = &GElevatorSend, ElevatorSetLock = &GElevatorLock,
            CassieEnqueue = &GCassieEnqueue, CassieClear = &GCassieClear, CassiePending = &GCassiePending,
            RoundCancelEnding = &GSimple0, IntercomSetState = &GIntercomState,
            EngageAllGenerators = &GSimple0,
            PlayerSetScale = &GScaleSet, PlayerSetGravity = &GGravitySet,
            PlayerSetAdminFlag = &GAdminFlag, PlayerMuteFlags = &GMuteRead, PlayerSetMuteFlags = &GMuteWrite,
            PlayerDisarm = &GSimple, PlayerRelease = &GSimple, DropItem = &GDrop,
            PlayerScale = &GScaleRead, PlayerGravity = &GGravityRead,
            PlayerAdminFlags = &GAdminRead, IntercomState = &GIntercomRead,
            CustomItemRegister = &GCustomRegister, CustomItemUnregisterOwner = &GCustomUnregisterOwner,
            CustomItemSpawnPlayer = &GCustomSpawnPlayer, CustomItemSpawnWorld = &GCustomSpawnWorld,
            CustomItemSetState = &GCustomSetState, CustomItemGetState = &GCustomGetState,
            CustomItemDestroy = &GCustomDestroy, CustomItemTypeOf = &GCustomTypeOf,
            CustomItemUnregisterType = &GCustomUnregisterType,
            CustomEffectRegister = &GEffectRegister, CustomEffectUnregisterOwner = &GEffectUnregisterOwner,
            CustomEffectUnregisterType = &GEffectUnregisterType, CustomEffectApply = &GEffectApply,
            CustomEffectRemove = &GEffectRemove, CustomEffectInfo = &GEffectInfo,
            CustomEffectSetState = &GEffectState, CustomEffectUpdateParams = &GEffectUpdate, CustomEffectList = &GEffectList,
            PlayerExplode = &GSimple, PlayerKillReason = &GKillReason, PlayerSetFakeRole = &GFakeRole, PlayerSetSeenRole = &GSeenRole,
            PlayerSetGhost = &GGhostSet, PlayerGhost = &GGhostRead,
            PlayerConsole = &GConsole, PlayerSpectated = &GSpectated, PlayerShowText = &GShowText,
            PlayerChangeText = &GChangeText, PlayerHideText = &GHideText,
            DecisionsListen = &GListen, DecisionNext = &GDecisionNext, DecisionAnswer = &GDecisionAnswer,
            HitNext = &GHitNext, ItemAccess = &GItemAccess, ItemSpend = &GItemSpend,
            PlayerFlags = &GFlagsRead, MapInfo = &GMapInfo, RoomPrefab = &GRoomPrefab,
            EffectAssign = &GEffectAssign, EffectEnd = &GEffectEnd, Dummies = &GDummies,
            SetJudge = &GSetJudge, PlayerStamina = &GStamina, PlayerSetStamina = &GSetStamina,
            EffectExtend = &GEffectExtend, ItemRemove = &GItemSpend, ItemCandies = &GItemCandies, ItemEnergy = &GItemEnergy,
            GrenadeSpawn = &GGrenade, TantrumSpawn = &GTantrum, VaseSpawn = &GVase, DoorTag = &GDoorTag,
            PlayerHint = &GHint, ScreenOpen = &GScreenOpen, ScreenAdd = &GScreenAdd, ScreenStyle = &GScreenStyle,
            ScreenText = &GScreenText, ScreenShow = &GHideText, ScreenClose = &GHideText,
            AttachmentTable = &GAttachmentTable, FirearmDetails = &GFirearmDetails, FirearmChange = &GFirearmChange,
            PickupDetails = &GPickupDetails, PickupChange = &GPickupChange, PickupAttachments = &GPickupAttachments,
            ItemDetails = &GItemDetails, JudgeText = &GText, ServerCommand = &GText, PlayerFacts = &GPlayerFacts,
            PlayerAddress = &GPlayerAddress, RoomRotation = &GRoomRotation, DoorForward = &GDoorForward,
            SettingsDefine = &GSettingsDefine, SettingsSend = &GSettingsSend, SettingsUpdate = &GSettingsUpdate, SettingsNext = &GSettingsNext,
            NewcomersListen = &GNewcomersListen, NewcomerNext = &GNewcomerNext, NewcomerAnswer = &GNewcomerAnswer,
            NewcomerPopup = &GNewcomerPopup, ConnectionState = &GConnectionState, ServerSlots = &GServerSlots,
            ServerPlayers = &GServerPlayers,
            Ragdolls = &GRagdolls, RagdollDetails = &GRagdollDetails, RagdollSpawn = &GRagdollSpawn, CorpseDestroy = &GCorpseDestroy,
            PocketNext = &GPocketNext, PocketDo = &GPocketDo, SinkholeSpawn = &GSinkholeSpawn, ImpactModule = &GImpactModule,
            AutosyncSend = &GAutosyncSend, RelativePosition = &GRelativePosition,
            PlayerGroup = &GPlayerGroup,
            PermissionCheck = &GPermissionCheck,
            PermissionRequest = &GPermissionRequest,
            PlayerLaunch = &GLaunch, RoomGravity = &GRoomGravity, RoomSetGravity = &GRoomGravitySet,
            PlayerHitmarker = &GHitmarker,
            RayAim = &GAim, DoorFacts = &GDoorFacts, DoorDeny = &GDoorDeny, LockerFacts = &GLockerFacts, LockerChange = &GLockerChange,
            ElevatorFacts = &GElevatorFacts, WarheadPanel = &GWarheadPanel, ThrowableChange = &GThrowableChange, GrenadeThrow = &GGrenadeThrow,
            PlayerCamera = &GCamera,
            WorldRequest = &GWorldRequest,
        };

    static void ServerSettingsTests()
    {
        var p = Player.GetByConnectionId(ConnectionId);
        ServerSettings.Define(new byte[5]);
        ServerSettings.Clear();
        Check(ServerSettings.TrySend(p, new byte[5]), "settings sent");
        Check(ServerSettings.TryUpdate(p, 333, 3, [1]) && !ServerSettings.TryUpdate(p, 334, 3, [1]), "setting updated");
        Check(ServerSettings.TryTakeAnswer(out var value) && value is { ConnectionId: 5, Type: 3, Id: 333, Value: [1] }, "setting value");
        Check(ServerSettings.TryTakeAnswer(out var tab) && tab is { ConnectionId: 5, Type: null, Id: 1, IsTabOpen: true }, "settings tab");
        Check(!ServerSettings.TryTakeAnswer(out _), "no more settings answers");
    }

    static void CheckGameplayApi()
    {
        Check(SlForgeGame.HasGameplayApiV1, "gameplay negotiated");
        PublicWorldTests();
        MapSnapshotTests();
        ServerSettingsTests();
        NewcomerTests();
        CorpseTests();
        PermissionTests();
            WorldRequestTests();
        MotionTests();
        Expect<ArgumentException>(() => SlForgeGame.SetGameplayApi(default));
        var p = Player.GetByConnectionId(ConnectionId);
        Check(p.TrySetRole(RoleTypeId.Scientist, RoleSpawnFlags.AssignInventory | RoleSpawnFlags.ShowIntroScreen)
            && lastRole == 6 && lastFlags == 5, "role flags passed unchanged");
        Check(p.TrySetRole(RoleTypeId.Scientist, RoleSpawnFlags.All) && lastFlags == 255, "All is -1 in public enum, 255 on wire");
        Check(p.TrySetRole(RoleTypeId.Scientist, RoleSpawnFlags.None) && lastFlags == 0, "None flags on wire");
        Check(p.TrySetRole(RoleTypeId.Scientist, (RoleSpawnFlags)8) && lastFlags == 8, "unknown flag bits preserved as wire byte");
        Expect<ArgumentOutOfRangeException>(() => p.TrySetRole(RoleTypeId.Scientist, (RoleSpawnFlags)(-2)));
        Expect<ArgumentOutOfRangeException>(() => p.TrySetRole(RoleTypeId.Scientist, (RoleSpawnFlags)256));
        Check(RoleSpawnFlagsWire.FromWireByte(255) == RoleSpawnFlags.All, "wire 255 decodes to All");
        Check(RoleSpawnFlagsWire.FromWireByte(5) == (RoleSpawnFlags.AssignInventory | RoleSpawnFlags.ShowIntroScreen), "wire combo decodes");
        Check(!p.TrySetRole(RoleTypeId.CustomRole), "native rejection propagated");
        Check(p.TryHeal(100, 0.8f) && health == 80, "heal delegates cap");
        Expect<ArgumentOutOfRangeException>(() => p.TryHeal(float.NaN));
        Expect<ArgumentOutOfRangeException>(() => p.TryHeal(1, 1.1f));
        Check(p.Stats.ReadCombat().HumeShield == 35 && p.Stats.ArtificialHealth == 20, "combat snapshot");
        Check(p.Inventory.TryGive(ItemTypeId.Medkit, out var serial) && serial == 99, "item grant serial");
        Check(p.Inventory.TryGiveAmmo(ItemTypeId.Ammo9, 20), "reserve ammo grant");
        Expect<ArgumentOutOfRangeException>(() => p.Inventory.TryGiveAmmo(ItemTypeId.Ammo9, 0));
        Check(!p.Inventory.TryGive(ItemTypeId.Ammo9, out _), "ammo cannot masquerade as item");
        Check(p.Inventory.TrySelect(99) && !p.Inventory.TrySelect(100), "selection outcome");
        var selectCalls = inventorySelectCalls;
        Item emptyItem = default;
        Check(!emptyItem.TrySelect() && !emptyItem.AsFirearm().TrySelect() && inventorySelectCalls == selectCalls,
            "zero-serial views cannot accidentally holster");
        Check(p.Inventory.TrySelect(0) && inventorySelectCalls == selectCalls + 1, "explicit inventory holster still delegates");
        Check(!p.Inventory.TryGetItem((ushort)0, out var missingItem) && missingItem == default,
            "zero-serial lookup does not need Player API");
        Check(!emptyItem.TryAsFirearm(out var missingGun) && missingGun == default &&
            !p.Inventory.TryGetFirearm(0, out missingGun) && missingGun == default, "zero-serial firearm lookup fails cleanly");
        Check(p.Inventory.TryRemoveFirst(ItemTypeId.Medkit) && p.Inventory.TryClear(), "remove/strip delegate");
        Check(p.Effects.TrySet("MovementBoost", 10, 5) && p.Effects.GetIntensity("MovementBoost") == 10, "effect mutation and read");
        Check(!p.Effects.TryGetIntensity("NotAnEffect", out _), "unknown effect not fabricated zero");
        Check(p.Effects.TryDisable("MovementBoost") && !p.Effects.IsEnabled("MovementBoost") && p.Effects.TryClear(), "effect disable and clear");
        Expect<ArgumentException>(() => p.Effects.TrySet("MovementBoost\0", 1));
        Expect<ArgumentOutOfRangeException>(() => p.Effects.TrySet("MovementBoost", 1, float.PositiveInfinity));
        Check(p.Inventory.TryGetFirearm(17, out var gun) && gun.MagazineAmmo == 14 && gun.ChamberedAmmo == 1 && gun.IsBusy && gun.Serial == 17 && gun.Owner == p, "firearm facade");
        Check(gun.LoadedRounds == 15 && gun.Item.TryAsFirearm(out var sameGun, out var gunState) &&
            sameGun == gun && gunState.LoadedRounds == 15 && !gunState.IsEmpty, "single firearm snapshot includes chamber rounds");
        Check(gun.Exists && gun.Read().AttachmentCode == 0, "firearm read");
        Check(!p.Inventory.TryGetFirearm(18, out var wrongGun) && wrongGun == default &&
            !p.Inventory.GetItem(18).TryAsFirearm(out wrongGun) && wrongGun == default, "no fabricated firearm");
        Check(Pickups.List.Single().SavedAmmo == null, "nullable pickup ammo");
        var room = Facility.Rooms.Single();
        Check(p.TryGetRoom(out var current) && current == room && room.Position.X == 7, "room snapshot");
        Check(room.TryBlackout(2, out var lights) && lights == 1, "room blackout");
        roomWorld++;
        Check(!room.TryBlackout(2, out _), "stale round room rejected");
        roomWorld--;
        Check(room.Exists && room.TryRefresh(out var freshRoom) && freshRoom == room, "room refresh");
        var door = Doors.List.Single();
        Check(door.ComponentIndex == 2 && !door.TargetOpen && door.Locks == 4, "door component identity");
        Check(door.TrySetOpen(true) && Doors.List.Single().TargetOpen, "door target update");
        Check(!new Door(door.Snapshot with { ComponentIndex = 99 }).TrySetOpen(false), "invalid door component");
        Check(door.Exists && door.TryRefresh(out var freshDoor) && freshDoor.ComponentIndex == 2, "door refresh");
        Check(Doors.TryGet(door.Handle, 2, out var fetchedDoor) && fetchedDoor.Handle == door.Handle, "door lookup by handle and component");
        var movedDoor = new Door(door.Snapshot with { Locks = 99 });
        Check(movedDoor == door && movedDoor.Equals(door) && movedDoor.GetHashCode() == door.GetHashCode(), "door identity ignores captured fields");
        Check(movedDoor.Snapshot.Locks == 99 && door.Snapshot.Locks == 4, "snapshots keep captured values");
        Check(Pickups.Get(new EntityHandle(70, 8)).Serial == 1, "pickup lookup by handle");
        Check(!Round.State.IsLocked && Round.State.ElapsedSeconds == null, "round nullable elapsed");
        Check(Round.TrySetLocked(true) && Round.State.IsLocked && Round.TryForceStart(), "round operations");
        Check(Respawn.Waves.Single().Tokens == 3 && Respawn.TryRequestWave(WaveType.Ntf), "wave observation and request");
        Check(AdminToys.List.Single().Scale.X == 2 && Warhead.TryRead(out var warhead) && warhead.IsEnabled && warhead.IsLocked, "toy and warhead observation");
        Check(Warhead.TryStart() && Warhead.TryCancel() && Warhead.TryForceTime(5f) && Warhead.TrySetLocked(true) && Warhead.TrySetEnabled(false), "warhead operations delegate");
        Expect<ArgumentOutOfRangeException>(() => Warhead.TryForceTime(float.NaN));
        Check(Elevator.TrySend(ElevatorGroup.LczA01, 1) && lastElevatorGroup == 2 && lastElevatorLevel == 1, "elevator send arguments");
        Check(Elevator.TrySend(ElevatorGroup.Scp953, 1) && lastElevatorGroup == 19 && lastElevatorLevel == 1, "PB2 SCP-953 elevator send arguments");
        Expect<ArgumentOutOfRangeException>(() => Elevator.TrySend((ElevatorGroup)99, 0));
        Check(Elevator.TrySetDynamicLock(ElevatorGroup.GateA01, true) && lastElevatorLock == 1, "elevator lock arguments");
        Check(Elevator.TrySetDynamicLock(ElevatorGroup.Scp953, true) && lastElevatorLockGroup == 19 && lastElevatorLock == 1, "PB2 SCP-953 elevator lock arguments");
        Check(Cassie.TryEnqueue("HELLO") && lastCassieText == "HELLO" && Cassie.TryGetPendingCount(out var cassiePending) && cassiePending == 1 && Cassie.TryClear() && Cassie.TryGetPendingCount(out var cassieCleared) && cassieCleared == 0, "cassie queue round trip");
        Expect<ArgumentOutOfRangeException>(() => Cassie.TryEnqueue("X", true, true, float.NaN));
        Expect<ArgumentException>(() => Cassie.TryEnqueue("   "));
        Check(Round.TryCancelEnding(), "round cancel ending delegates");
        Check(Intercom.TrySetState(IntercomState.Cooldown) && lastIntercomState == 3, "intercom state delegates");
        Check(Facility.TryEngageAllGenerators(), "engage all generators delegates");
        Check(p.Movement.TrySetScale(new(1, -1, 1)) && lastVec3 == (1f, -1f, 1f), "a mirrored scale delegates");
        Check(p.Movement.TrySetScale(new(2, 3, 4)) && lastVec3 == (2f, 3f, 4f), "scale delegates");
        Expect<ArgumentOutOfRangeException>(() => p.Movement.TrySetScale(default));
        Check(p.Movement.TrySetGravity(new(0, -9.8f, 0)) && lastVec3 == (0f, -9.8f, 0f), "gravity delegates");
        Check(p.TrySetAdminFlag(AdminFlag.GodMode, true) && lastAdminFlag == 2u && lastAdminOn == 1, "admin flag delegates");
        Expect<ArgumentOutOfRangeException>(() => p.TrySetAdminFlag(AdminFlag.GodMode | AdminFlag.BypassMode, true));
        Check(p.TrySetMuteFlags(VoiceMuteFlags.GlobalRegular) && p.TryGetMuteFlags(out var muteFlags) && muteFlags == VoiceMuteFlags.GlobalRegular, "mute flags round trip");
        Check(p.TryDisarm() && p.TryRelease(), "disarm/release delegate");
        Check(p.TryExplode() && p.TryKill("Zażółć") && killReason == "Zażółć", "explode and kill with a reason");
        Expect<ArgumentException>(() => p.TryKill(""));
        Check(p.TrySetFakeRole(RoleTypeId.Scp173) && fakeRole == 0 && !p.TrySetFakeRole(RoleTypeId.None)
            && fakeRole == 0 && p.TryResetFakeRole() && fakeRole == -1, "fake role");
        Check(!p.IsGhost && p.TrySetGhost(true) && p.IsGhost && p.TrySetGhost(false) && !p.IsGhost, "ghost");
        // Carried item actions preserve both the serial and its insertion identity.
        Check(p.Inventory.GetItem(17).TryDrop() && lastDropSerial == 17u, "item facade forwards exact serial");
        p.Inventory.GetItem(18).Drop();
        Check(lastDropSerial == 18u, "item Drop cannot select the first item instead");
        inventoryGeneration++;
        Check(gun != p.Inventory.GetFirearm(17) && !gun.Exists && !gun.Item.TryDrop(), "stale serial does not revive after reinsertion");
        Check(p.Inventory.TrySetAmmo(ItemTypeId.Ammo9, 31) && p.Inventory.GetAmmo(ItemTypeId.Ammo9) == 31, "reserve is an exact amount");
        Check(p.Inventory.TrySetAmmo(ItemTypeId.Ammo9, 0) && p.Inventory.GetAmmo(ItemTypeId.Ammo9) == 0, "reserve can be set to zero");
        Check(!p.Inventory.TrySetAmmo(ItemTypeId.Ammo9, 100), "above-limit reserve refused");
        inventoryGeneration--;
        Check(p.Inventory.TryDrop(42) && lastDropSerial == 42u, "drop item delegates");
        Check(p.Movement.TryGetScale(out var readScale) && readScale == new System.Numerics.Vector3(2, 3, 4), "scale read delegates");
        Check(p.Movement.TryGetGravity(out var readGravity) && readGravity == new System.Numerics.Vector3(0, -9.8f, 0), "gravity read delegates");
        Check(p.TryGetAdminFlags(out var adminFlags) && adminFlags == AdminFlag.GodMode, "admin flags read delegates");
        Check(Intercom.TryGetState(out var intercomState) && intercomState == IntercomState.Cooldown, "intercom state read delegates");
        Check(p.Movement.Scale == new System.Numerics.Vector3(2, 3, 4), "scale property reads through");
        Check(p.Movement.Gravity == new System.Numerics.Vector3(0, -9.8f, 0), "gravity property reads through");
        var customProbe = new CountingPlugin { Id = "fixture" };
        var registration = customProbe.CustomItems.Register("fixture:tonic", ItemTypeId.Medkit);
        Check(registration.Generation == 1, "custom item registration delegates");
        Check(CustomItems.TrySpawnToPlayer(p, "fixture:tonic", out var customInstance)
            && customInstance.Serial == 42 && customInstance.Generation == 7 && customInstance.Exists,
            "custom item spawn delegates");
        Check(customInstance.TrySetState("charged:1") && customInstance.TryGetState(out var customState) && customState == "charged:1",
            "custom item state round trip");
        var staleInstance = new CustomItemInstance(customInstance.Serial, customInstance.Generation + 1, "fixture:tonic");
        Check(!staleInstance.TryGetState(out _) && !staleInstance.TrySetState("x") && !staleInstance.Exists,
            "stale custom item handle rejected");
        Check(CustomItems.TryGetTypeId(customInstance.Serial, out var observedType) && observedType == "fixture:tonic",
            "custom item type observation");
        Check(customInstance.TryDestroy() && !customInstance.Exists, "custom item destroy delegates");
        Expect<InvalidOperationException>(() => customProbe.CustomItems.Register("fixture:tonic", ItemTypeId.Medkit));
        // (duplicate registration by the same plugin is rejected locally before the host call)
        registration.Dispose();
        var regen = customProbe.CustomEffects.Register("fx:regen", 0.5f);
        Check(regen.Generation == 8, "custom effect registration generation");
        Expect<InvalidOperationException>(() => customProbe.CustomEffects.Register("fx:regen", 0.5f));
        Expect<ArgumentOutOfRangeException>(() => customProbe.CustomEffects.Register("fx:bad", float.NaN));
        Expect<ArgumentOutOfRangeException>(() => CustomEffects.Apply(p, "fx:regen", 1, 3601, 1));
        Expect<ArgumentException>(() => CustomEffects.Apply(p, "fx:regen", 1, 1, 1, "x\0y"));
        var fx = customProbe.CustomEffects.Apply(p, "fx:regen", 2, 3, 4, "a");
        Check(fx.Generation == 9 && fx.ReadSnapshot() == new CustomEffectSnapshot("fx:regen", 2, 3, 4, "a"),
            "effect fields from ABI");
        Check(CustomEffects.GetInstances(p, "fx:regen").Single() == fx, "stack list");
        Check(fx.TrySetState("regen:✓") && fx.TryGetState(out var fxState) && fxState == "regen:✓",
            "effect state UTF8 round trip");
        Check(fx.TryUpdateParams(1, 4, 2) && fx.TryExtend(1) && fx.ReadSnapshot().RemainingSeconds == 5,
            "refresh and extend");
        Check(fx.TryRemove() && !fx.Exists && !fx.TryRemove(), "removed generation rejected");
        Check(regen.Unregister() && !regen.Unregister(), "generation-bound type unregister");
        PublicPlayerTests(p);
        PublicContentTests(p);
        var oldEffects = customProbe.CustomEffects;
        customProbe.ClearCustomEffectRegistrations();
        Expect<ObjectDisposedException>(() => oldEffects.Apply(p, "fx:regen", 1, 1, 1));
        Check(Broadcasts.TrySend("hello all", 2.5f) && lastBroadcastText == "hello all" && lastBroadcastDuration == 3 && lastBroadcastFlags == 0, "broadcast to all with ceiling duration");
        Broadcasts.Send("again", 1f, BroadcastFlags.Truncated);
        Check(lastBroadcastFlags == 1, "broadcast flags pass through");
        Check(p.TrySendBroadcast("only you", 4f) && lastBroadcastText == "only you" && lastBroadcastDuration == 4, "targeted broadcast");
        Expect<ArgumentOutOfRangeException>(() => Broadcasts.TrySend("x", float.NaN));
        Expect<ArgumentOutOfRangeException>(() => Broadcasts.TrySend("x", 3601f));
        Expect<ArgumentException>(() => Broadcasts.TrySend("  ", 1f));
        Check(p.TryDamage(25f, out var died, DamageTranslation.Bleeding) && !died && lastDamageAmount == 25f && lastDamageTranslation == (int)DamageTranslation.Bleeding, "universal damage delegates");
        Check(p.Damage(200f), "lethal damage reports died");
        Expect<ArgumentOutOfRangeException>(() => p.TryDamage(float.NaN, out _));
        Check(Physics.TryRaycast(new(0, 10, 0), new(0, -2, 0), 20f, out var rayHit) && rayHit.Distance == 20f && rayHit.Point.Y == -10f && rayHit.Normal.Y == 1f && rayHit.Layer == 3, "raycast hit fields");
        Check(!Physics.TryRaycast(new(0, 10, 0), new(0, -1, 0), 0.5f, out _), "raycast miss beyond max distance");
        AimTests(p);
        Check(p.TryGetHitboxes(out var hitboxes) && hitboxes.Boxes.Count == 2 && hitboxes.Boxes[0].Type == HitboxType.Headshot && hitboxes.Boxes[0].Index == 5 && hitboxes.CenterOfMass.Y == 0.95f && hitboxes.YawDegrees == 90, "player hitboxes and center of mass");
        raycastPlayersHit = true;
        Check(Physics.TryRaycastPlayers(new(0, 1.6f, 0), new(0, 0, 1), 50f, out var playerHit) && playerHit.Hitbox == HitboxType.Headshot && playerHit.Distance == 3f && playerHit.TryGetPlayer(out var struck) && struck == p, "raycast players hits headshot");
        raycastPlayersHit = false;
        Check(!Physics.TryRaycastPlayers(new(0, 1.6f, 0), new(0, 1, 0), 50f, out _), "raycast players miss");
        contextReady = false;
        ExpectReason(GameApiUnavailableReason.ContextRejected, () => _ = Doors.List);
        contextReady = true;
        int before = nativeCalls;
        Exception? error = null;
        var worker = new Thread(() => { try { _ = Round.State; } catch (Exception e) { error = e; } });
        worker.Start(); worker.Join();
        Check(error is GameApiUnavailableException { Reason: GameApiUnavailableReason.WrongThread } && before == nativeCalls,
            "gameplay foreign thread rejected before ABI");
        playerGeneration++;
        Check(!p.TrySetRole(RoleTypeId.ClassD) && !p.TryKill(), "stale player mutation rejected");
        Check(!p.Movement.TryGetScale(out _) && !p.Movement.TryGetGravity(out _) && !p.TryGetAdminFlags(out _),
            "stale readbacks rejected");
        Expect<GameEntityUnavailableException>(() => _ = p.Movement.Scale);
        Expect<GameEntityUnavailableException>(() => _ = p.Movement.Gravity);
        Check(Player.GetByConnectionId(ConnectionId).TryKill(), "current player kill delegate");
        SlForgeGame.SetApi(CreateTable());
        Check(!SlForgeGame.HasGameplayApiV1, "base reconfiguration clears gameplay extension");
        Expect<NotSupportedException>(() => _ = Round.State);
        int beforeCaptureWithoutCapability = nativeCalls;
        Expect<NotSupportedException>(() => _ = Map.Capture());
        Check(nativeCalls == beforeCaptureWithoutCapability, "map capture fails closed before any host call without GameplayApiV1");
        health = 55; maxHealth = 100;
    }

    static int GPlayer(EntityHandle h) { int status = Status(); return status != 0 ? status : ValidPlayer(h) ? 0 : 2; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GRole(IntPtr c, EntityHandle h, int r, uint f) { int s = GPlayer(h); if (s != 0) return s; if (r == 17) return 2; lastRole = r; lastFlags = (int)f; return 0; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GHeal(IntPtr c, EntityHandle h, float a, float cap) { int s = GPlayer(h); if (s == 0) health = Math.Max(health, Math.Min(health+a, maxHealth*cap)); return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GKill(IntPtr c, EntityHandle h) => GPlayer(h);
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GGive(IntPtr c, EntityHandle h, int item, uint amount, uint* serial) { int s = GPlayer(h); if (s != 0) return s; if (item == 29 && amount > 0) { *serial = 0; return 0; } if (item == 14 && amount == 0) { medkitsGiven++; *serial = 99; return 0; } return 2; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GSelect(IntPtr c, EntityHandle h, uint serial, ulong generation)
    {
        inventorySelectCalls++;
        int status = GPlayer(h);
        return status != 0 ? status : serial is 0 or 99 ? 0 : 2;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GRemove(IntPtr c, EntityHandle h, int item) { int s = GPlayer(h); return s != 0 ? s : item == 14 ? 0 : 2; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GSimple(IntPtr c, EntityHandle h) => GPlayer(h);
    static string? killReason; static int fakeRole = -1; static int ghost;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GKillReason(IntPtr c, EntityHandle h, byte* p, int len) { killReason = System.Text.Encoding.UTF8.GetString(new ReadOnlySpan<byte>(p, len)); return GPlayer(h); }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GFakeRole(IntPtr c, EntityHandle h, int role) { fakeRole = role; return GPlayer(h); }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GSeenRole(IntPtr c, EntityHandle h, EntityHandle viewer, int role, int unit) => GPlayer(h);
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GGhostSet(IntPtr c, EntityHandle h, int on) { ghost = on; return GPlayer(h); }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GGhostRead(IntPtr c, EntityHandle h, int* value) { *value = ghost; return GPlayer(h); }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GConsole(IntPtr c, EntityHandle h, byte* p, int len, byte* color, int colorLen) => GPlayer(h);
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GSpectated(IntPtr c, EntityHandle h, uint* netId) { *netId = 0; return GPlayer(h); }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GShowText(IntPtr c, EntityHandle h, byte* p, int len, float* place, int count, int* id) { *id = 7; return count == 23 ? GPlayer(h) : 3; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GChangeText(IntPtr c, EntityHandle h, int id, byte* p, int len, float* place, int count) => id == 7 && count == 23 ? GPlayer(h) : 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GHint(IntPtr c, EntityHandle h, byte* p, int len, float seconds) => GPlayer(h);
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GScreenOpen(IntPtr c, EntityHandle h, int hasOrder, int order, int* id) { *id = 7; return GPlayer(h); }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GScreenAdd(IntPtr c, EntityHandle h, int screen, int parent, byte* p, int len, int* id) { *id = p == null ? 1 : 2; return screen == 7 ? GPlayer(h) : 2; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GScreenStyle(IntPtr c, EntityHandle h, int screen, int element, float* styles, int count) => screen == 7 && styles[0] == 30 && styles[1] == 0.5f ? GPlayer(h) : 3;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GScreenText(IntPtr c, EntityHandle h, int screen, int element, byte* p, int len) => screen == 7 && p != null ? GPlayer(h) : 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GHideText(IntPtr c, EntityHandle h, int id) => id == 7 ? GPlayer(h) : 2;
    static readonly Queue<int[]> SettingAnswers = new([[5, 1, 3, 333], [5, 2, 1, 1]]);
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GSettingsDefine(IntPtr c, byte* p, int len) => p == null || len == 5 ? 0 : 3;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GSettingsSend(IntPtr c, EntityHandle h, byte* p, int len) => len == 5 ? GPlayer(h) : 3;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GSettingsUpdate(IntPtr c, EntityHandle h, int id, int type, byte* p, int len) => id == 333 && type == 3 && len == 1 ? GPlayer(h) : 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GSettingsNext(IntPtr c, int* values, byte* p, int cap, int* written)
    {
        bool isAny = SettingAnswers.TryDequeue(out int[]? answer);
        for (int i = 0; i < 4; i++)
            values[i] = isAny ? answer![i] : 0;
        p[0] = 1;
        *written = isAny && answer![1] == 1 ? 1 : 0;
        return 0;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GEffectAssign(IntPtr c, EntityHandle h, byte* p, int len, int intensity) => GPlayer(h);
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GEffectEnd(IntPtr c, EntityHandle h, byte* p, int len) => GPlayer(h);
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GDummies(IntPtr c, EntityHandle* dummies, int len, int* count) { *count = 0; return 0; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GSetJudge(IntPtr c, IntPtr judge)
    {
        hasJudge = judge != 0;
        return 0;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GStamina(IntPtr c, EntityHandle h, float* stamina) { *stamina = 1; return GPlayer(h); }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GSetStamina(IntPtr c, EntityHandle h, float stamina) => GPlayer(h);
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GEffectExtend(IntPtr c, EntityHandle h, byte* p, int len, int intensity, float duration) => GPlayer(h);
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GItemCandies(IntPtr c, EntityHandle h, int serial, byte* candies, int len) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GItemEnergy(IntPtr c, EntityHandle h, int serial, float energy) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GAttachmentTable(IntPtr c, int item, int* p, int n, int* count) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GFirearmDetails(IntPtr c, EntityHandle h, int serial, int* p, int n, int* count) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GFirearmChange(IntPtr c, EntityHandle h, int serial, int what, int value) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GPickupDetails(IntPtr c, EntityHandle h, int* p, int n, int* count) => ReadMovingPickup(p, n, count);
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GPickupChange(IntPtr c, EntityHandle h, int what, float* p, int n) => MovePickup(what, p, n);
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GPickupAttachments(IntPtr c, EntityHandle h, uint code) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GGrenade(IntPtr c, EntityHandle h, int item, float x, float y, float z, float fuse) => GPlayer(h);
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GTantrum(IntPtr c, float x, float y, float z) => 0;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GVase(IntPtr c, int item, float x, float y, float z) => 0;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GDoorTag(IntPtr c, uint id, uint component, byte* p, int len, int* count) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GItemDetails(IntPtr c, EntityHandle h, int serial, int* values, int len, int* count) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GText(IntPtr c, byte* p, int len) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GPlayerFacts(IntPtr c, EntityHandle h, int* values, int len, int* count) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GPlayerAddress(IntPtr c, EntityHandle h, byte* p, int capacity, int* count) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GRoomRotation(IntPtr c, ulong world, uint index, float* rotation) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GDoorForward(IntPtr c, uint id, float* forward) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GListen(IntPtr c, int mask)
    {
        listenedTo = mask;
        return 0;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GDecisionNext(IntPtr c, int after, int* values, int len)
    {
        if (heldActions.Find(held => held[0] > after) is not { } next) return 2;
        next.CopyTo(new Span<int>(values, len));
        return 0;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GDecisionAnswer(IntPtr c, int id, int allow, int grant, int scenario, int role)
    {
        if (heldActions.RemoveAll(held => held[0] == id) == 0) return 2;
        answers.Add((id, allow != 0, grant != 0, scenario, role));
        return 0;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GHitNext(IntPtr c, int* values, int len, float* amounts, int count) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GItemAccess(IntPtr c, EntityHandle h, int serial, int open, int* permissions, int* single) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GItemSpend(IntPtr c, EntityHandle h, int serial) => 2;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GFlagsRead(IntPtr c, EntityHandle h, int* flags) { *flags = 0; return GPlayer(h); }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GMapInfo(IntPtr c, int* seed, int* holiday) { *seed = 1; *holiday = 0; return 0; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GRoomPrefab(IntPtr c, ulong world, uint index, byte* p, int capacity, int* count) => 2;
    static bool GName(byte* p, int len)
    {
        var name = System.Text.Encoding.UTF8.GetString(new ReadOnlySpan<byte>(p, len));
        return name is "MovementBoost" or "FogControl";
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GEffectRead(IntPtr c, EntityHandle h, byte* p, int len, int* value) { int s = GPlayer(h); if (s != 0) return s; if (!GName(p,len)) return 2; *value = effectValue; return 0; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GEffectSet(IntPtr c, EntityHandle h, byte* p, int len, uint value, float d) { int s = GPlayer(h); if (s != 0) return s; if (!GName(p,len)) return 2; effectValue = (byte)value; return 0; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GClear(IntPtr c, EntityHandle h) { int s = GPlayer(h); if (s == 0) effectValue = 0; return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GFirearm(IntPtr c, EntityHandle h, uint serial, ulong generation, FirearmStateNative* o) { int s = GPlayer(h); if (s != 0) return s; if (serial != 17 || generation != inventoryGeneration) return 2; *o = new() { ItemType = 41, Magazine = 14, Chambered = 1, Busy = 1 }; return 0; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GPickups(IntPtr c, PickupStateNative* o, int cap, int* n) { int s = Status(); return s != 0 ? s : Copy(new[] { new PickupStateNative { Handle = new(70, 8), ItemType = 14, Serial = 1, SavedAmmo = -1 } }, o, cap, n); }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GRooms(IntPtr c, RoomStateNative* o, int cap, int* n)
    {
        int status = Status();
        if (status != 0) return status;
        var row = RoomRow;
        if (!includeForeignMapRoom) return Copy(new[] { row }, o, cap, n);
        var foreign = row;
        foreign.WorldId++;
        return Copy(new[] { row, foreign }, o, cap, n);
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GCurrentRoom(IntPtr c, EntityHandle h, RoomStateNative* o) { int s = GPlayer(h); if (s == 0) *o = RoomRow; return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GBlackout(IntPtr c, ulong world, uint i, float t, uint* n) { int s = Status(); if (s != 0) return s; if (world != roomWorld || i != 1) return 2; *n = 1; return 0; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GDoors(IntPtr c, DoorStateNative* o, int cap, int* n)
    {
        int status = Status();
        if (status != 0) return status;
        var handle = DoorHandle;
        if (replaceCapturedDoor) handle = new EntityHandle(handle.Id, handle.Generation + 1);
        return Copy(new[] { new DoorStateNative { Handle = handle, Component = 2, Room = 1,
            Open = doorOpen ? 1 : 0, Locks = 4 } }, o, cap, n);
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GDoorOpen(IntPtr c, EntityHandle h, uint i, int open) { int s = Status(); if (s != 0) return s; if (h != DoorHandle || i != 2) return 2; doorOpen = open != 0; return 0; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GRound(IntPtr c, RoundStateNative* o) { int s = Status(); if (s == 0) *o = new() { Locked = roundLocked ? 1 : 0 }; return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GRoundLock(IntPtr c, int value) { int s = Status(); if (s == 0) roundLocked = value != 0; return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GStart(IntPtr c) => Status();
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GWaves(IntPtr c, WaveStateNative* o, int cap, int* n) { int s = Status(); return s != 0 ? s : Copy(new[] { new WaveStateNative { Wave = 0, Tokens = 3 } }, o, cap, n); }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GWave(IntPtr c, int wave) { int s = Status(); return s != 0 ? s : wave == 0 ? 0 : 2; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GToys(IntPtr c, ToyStateNative* o, int cap, int* n) { int s = Status(); return s != 0 ? s : Copy(new[] { new ToyStateNative { Handle = new(100, 10), ScaleX = 2 } }, o, cap, n); }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GWarhead(IntPtr c, WarheadStateNative* o) { int s = Status(); if (s == 0) *o = new() { Enabled = 1, Locked = 1 }; return s; }
    static int lastElevatorGroup, lastElevatorLockGroup, lastElevatorLock;
    static uint lastElevatorLevel, lastAdminFlag, lastDropSerial;
    static int lastAdminOn, lastIntercomState, cassieCount;
    static string? lastCassieText;
    static float lastVecX, lastVecY, lastVecZ;
    static (float, float, float) lastVec3 => (lastVecX, lastVecY, lastVecZ);
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GSimple0(IntPtr c) => Status();
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GWarheadForce(IntPtr c, float s) => Status();
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GSimpleFlag(IntPtr c, int v) => Status();
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GElevatorSend(IntPtr c, int group, uint level) { int s = Status(); if (s == 0) { lastElevatorGroup = group; lastElevatorLevel = level; } return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GElevatorLock(IntPtr c, int group, int locked)
    {
        int status = Status();
        if (status == 0)
        {
            lastElevatorLockGroup = group;
            lastElevatorLock = locked;
        }
        return status;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GCassieEnqueue(IntPtr c, byte* p, int len, int bg, int mode, float pr) { int s = Status(); if (s == 0) { lastCassieText = System.Text.Encoding.UTF8.GetString(new ReadOnlySpan<byte>(p, len)); cassieCount++; } return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GCassieClear(IntPtr c) { int s = Status(); if (s == 0) cassieCount = 0; return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GCassiePending(IntPtr c, int* o) { int s = Status(); if (s == 0) *o = cassieCount; return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GIntercomState(IntPtr c, int state) { int s = Status(); if (s == 0) lastIntercomState = state; return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GVec3(IntPtr c, EntityHandle h, float x, float y, float z) { int s = GPlayer(h); if (s == 0) { lastVecX = x; lastVecY = y; lastVecZ = z; } return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GAdminFlag(IntPtr c, EntityHandle h, uint flag, int on) { int s = GPlayer(h); if (s == 0) { lastAdminFlag = flag; lastAdminOn = on; } return s; }
    static int muteValue;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GMuteRead(IntPtr c, EntityHandle h, int* o) { int s = GPlayer(h); if (s == 0) *o = muteValue; return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GMuteWrite(IntPtr c, EntityHandle h, int flags) { int s = GPlayer(h); if (s == 0) muteValue = flags; return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GDrop(IntPtr c, EntityHandle h, uint serial, ulong generation) { int s = GPlayer(h); if (serial == 17 && generation != 0 && generation != inventoryGeneration) return 2; if (s == 0) lastDropSerial = serial; return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GScaleRead(IntPtr c, EntityHandle h, float* x, float* y, float* z) { int s = GPlayer(h); if (s == 0) { *x = scaleX; *y = scaleY; *z = scaleZ; } return s; }
    static float scaleX, scaleY, scaleZ, gravityX, gravityY, gravityZ;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GScaleSet(IntPtr c, EntityHandle h, float x, float y, float z) { int s = GPlayer(h); if (s == 0) { scaleX = x; scaleY = y; scaleZ = z; lastVecX = x; lastVecY = y; lastVecZ = z; } return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GGravitySet(IntPtr c, EntityHandle h, float x, float y, float z) { int s = GPlayer(h); if (s == 0) { gravityX = x; gravityY = y; gravityZ = z; lastVecX = x; lastVecY = y; lastVecZ = z; } return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GGravityRead(IntPtr c, EntityHandle h, float* x, float* y, float* z) { int s = GPlayer(h); if (s == 0) { *x = gravityX; *y = gravityY; *z = gravityZ; } return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GAdminRead(IntPtr c, EntityHandle h, int* o) { int s = GPlayer(h); if (s == 0) *o = (int)lastAdminFlag; return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GIntercomRead(IntPtr c, int* o) { int s = Status(); if (s == 0) *o = lastIntercomState; return s; }
    static readonly System.Collections.Generic.Dictionary<(ushort, ulong), string> customStates = new();
    static readonly System.Collections.Generic.HashSet<string> customTypes = new();
    static int WriteCustomText(string value, byte* o, int cap, int* written)
    {
        var bytes = System.Text.Encoding.UTF8.GetBytes(value);
        *written = bytes.Length;
        int take = Math.Min(bytes.Length, cap);
        for (int i = 0; i < take; i++) o[i] = bytes[i];
        return 0;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GCustomRegister(IntPtr c, byte* id, int idLen, int appearance, byte* owner, int ownerLen, ulong* generation)
    {
        int s = Status(); if (s == 0) { var t = System.Text.Encoding.UTF8.GetString(new ReadOnlySpan<byte>(id, idLen)); if (!customTypes.Add(t)) return 2; *generation = 1; }
        return s;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GCustomUnregisterOwner(IntPtr c, byte* owner, int ownerLen, int* destroyed) { *destroyed = 0; customTypes.Clear(); customStates.Clear(); return Status(); }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GCustomUnregisterType(IntPtr c, byte* type, int typeLen, ulong generation, int* destroyed)
    {
        *destroyed = 0;
        var status = Status();
        if (status != 0) return status;
        return generation == 1 && customTypes.Remove(System.Text.Encoding.UTF8.GetString(
            new ReadOnlySpan<byte>(type, typeLen))) ? 0 : 2;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GCustomSpawnPlayer(IntPtr c, EntityHandle h, byte* type, int typeLen, uint* serial, ulong* generation)
    {
        int s = GPlayer(h); if (s == 0) { *serial = 42; *generation = 7; customStates[(42, 7)] = ""; }
        return s;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GCustomSpawnWorld(IntPtr c, byte* type, int typeLen, float x, float y, float z, float qx, float qy, float qz, float qw, uint* serial, ulong* generation)
    {
        int s = Status(); if (s == 0) { *serial = 43; *generation = 8; customStates[(43, 8)] = ""; }
        return s;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GCustomSetState(IntPtr c, uint serial, ulong generation, byte* text, int len)
    {
        int s = Status(); if (s == 0 && customStates.ContainsKey(((ushort)serial, generation)))
            customStates[((ushort)serial, generation)] = System.Text.Encoding.UTF8.GetString(new ReadOnlySpan<byte>(text, len));
        else if (s == 0) return 2;
        return s;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GCustomGetState(IntPtr c, uint serial, ulong generation, byte* o, int cap, int* written)
    {
        int s = Status(); if (s == 0 && customStates.TryGetValue(((ushort)serial, generation), out var state)) return WriteCustomText(state, o, cap, written);
        return s == 0 ? 2 : s;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GCustomDestroy(IntPtr c, uint serial, ulong generation)
    {
        int s = Status(); if (s == 0 && customStates.Remove(((ushort)serial, generation))) return 0;
        return s == 0 ? 2 : s;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GCustomTypeOf(IntPtr c, uint serial, ulong generation, byte* o, int cap, int* written)
    {
        int s = Status();
        if (s == 0 && (generation == 0 ? customStates.Keys.Any(k => k.Item1 == serial) : customStates.ContainsKey(((ushort)serial, generation))))
            return WriteCustomText("fixture:tonic", o, cap, written);
        return s == 0 ? 2 : s;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GCombat(IntPtr c, EntityHandle h, CombatStatsNative* o) { int s = GPlayer(h); if (s == 0) *o = new() { Health = health, MaxHealth = maxHealth, HumeShield = 35, ArtificialHealth = 20 }; return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GBroadcast(IntPtr c, byte* p, int len, int duration, uint flags) { int s = Status(); if (s == 0) { lastBroadcastText = System.Text.Encoding.UTF8.GetString(new ReadOnlySpan<byte>(p, len)); lastBroadcastDuration = duration; lastBroadcastFlags = flags; } return s; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GBroadcastTarget(IntPtr c, EntityHandle h, byte* p, int len, int duration, uint flags) { int s = GPlayer(h); if (s == 0) { lastBroadcastText = System.Text.Encoding.UTF8.GetString(new ReadOnlySpan<byte>(p, len)); lastBroadcastDuration = duration; lastBroadcastFlags = flags; } return s; }
    static CustomEffectSnapshot? mockEffect;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GEffectRegister(IntPtr c, byte* id, int n, byte* owner, int m, float interval, ulong* generation)
    { *generation = 8; return Status(); }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GEffectUnregisterOwner(IntPtr c, byte* id, int n, int* removed)
    { *removed = 0; return Status(); }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GEffectUnregisterType(IntPtr c, byte* id, int n, ulong generation, int* removed)
    { *removed = 0; return generation == 8 ? Status() : 2; }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GEffectApply(IntPtr c, EntityHandle h, byte* id, int n, float intensity, float duration,
        float heal, byte* state, int len, ulong* generation)
    {
        *generation = 9;
        mockEffect = new(System.Text.Encoding.UTF8.GetString(id, n), intensity, duration, heal,
            System.Text.Encoding.UTF8.GetString(new ReadOnlySpan<byte>(state, len)));
        return GPlayer(h);
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GEffectRemove(IntPtr c, EntityHandle h, ulong incarnation, ulong generation)
    {
        if (generation != 9 || mockEffect is null) return 2;
        mockEffect = null;
        return GPlayer(h);
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GEffectInfo(IntPtr c, EntityHandle h, ulong incarnation, ulong generation, float* intensity,
        float* remaining, float* heal, byte* state, int cap, int* written)
    {
        if (generation != 9 || mockEffect is not { } fx) return 2;
        *intensity = fx.Intensity;
        *remaining = fx.RemainingSeconds;
        *heal = fx.HealPerSecond;
        return WriteCustomText(fx.State, state, cap, written);
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GEffectState(IntPtr c, EntityHandle h, ulong incarnation, ulong generation, byte* state, int n)
    {
        if (generation != 9 || mockEffect is not { } fx) return 2;
        mockEffect = fx with { State = System.Text.Encoding.UTF8.GetString(new ReadOnlySpan<byte>(state, n)) };
        return GPlayer(h);
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GEffectUpdate(IntPtr c, EntityHandle h, ulong incarnation, ulong generation,
        float intensity, float duration, float heal)
    {
        if (generation != 9 || mockEffect is not { } fx) return 2;
        mockEffect = fx with { Intensity = intensity, RemainingSeconds = duration, HealPerSecond = heal };
        return GPlayer(h);
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GEffectList(IntPtr c, EntityHandle h, ulong incarnation, byte* type, int len,
        ulong* output, int cap, int* count) =>
        Copy(mockEffect is null ? Array.Empty<ulong>() : new ulong[] { 9 }, output, cap, count);

    static float lastDamageAmount;
    static int lastDamageTranslation;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GDamage(IntPtr c, EntityHandle victim, EntityHandle attacker, float amount, int translation, int* died)
    {
        int s = GPlayer(victim);
        if (s == 0 && attacker.Generation != 0) s = GPlayer(attacker);
        if (s == 0) { lastDamageAmount = amount; lastDamageTranslation = translation; *died = amount >= 100 ? 1 : 0; health -= amount; }
        return s;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GHitboxes(IntPtr c, EntityHandle h, HitboxStateNative* o, int cap, int* n)
    {
        int s = GPlayer(h);
        return s != 0 ? s : Copy(new[] {
            new HitboxStateNative { Kind = 2, Index = 5, CenterY = 1.6f, SizeX = 0.4f, SizeY = 0.3f, SizeZ = 0.4f },
            new HitboxStateNative { Kind = 0, Index = 0, CenterY = 0.9f, SizeX = 0.6f, SizeY = 1.0f, SizeZ = 0.4f },
        }, o, cap, n);
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GCenterOfMass(IntPtr c, EntityHandle h, CenterOfMassNative* o)
    {
        int s = GPlayer(h);
        if (s == 0) *o = new() { PositionY = 0.95f, Yaw = 90 };
        return s;
    }
    static bool raycastPlayersHit;
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GRaycastPlayers(IntPtr c, float ox, float oy, float oz, float dx, float dy, float dz, float max, EntityHandle exclude, PlayerHitNative* o)
    {
        int s = Status();
        if (s == 0)
        {
            *o = new() { Handle = new(ConnectionId, playerGeneration), Kind = 2, Index = 5, Distance = 3f, PositionX = ox, PositionY = oy - 3, PositionZ = oz, Hit = raycastPlayersHit ? 1 : 0 };
        }
        return s;
    }
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int GRaycast(IntPtr c, float ox, float oy, float oz, float dx, float dy, float dz, float max, uint mask, RaycastHitNative* o)
    {
        int s = Status();
        if (s == 0) *o = new() { PositionX = ox, PositionY = oy - max, PositionZ = oz, NormalY = 1, Distance = max, Hit = max > 1 ? 1 : 0, Layer = 3, Group = 7 };
        return s;
    }
}
