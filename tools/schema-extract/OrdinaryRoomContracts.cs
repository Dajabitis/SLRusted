using Mono.Cecil;
using Mono.Cecil.Cil;

internal static partial class OrdinaryContracts
{
    const string Inter = "Interactables.Interobjects.", Basic=Inter+"BasicDoor", Checkpoint=Inter+"CheckpointDoor",
        Pryable=Inter+"PryableDoor", Elevator=Inter+"ElevatorDoor", Airlock=Inter+"AirlockController",
        AudioLog="MapGeneration.Spawnables.AudioLog", Color="UnityEngine.Color", Vector2="UnityEngine.Vector2",
        Workstation="InventorySystem.Items.Firearms.Attachments.WorkstationController",
        Phone="PlayerRoles.Voice.LandlinePhones.LandlinePhone", Scp914="Scp914.Scp914Controller",
        Bowl="Interactables.Interobjects.Scp330Interobject";
    const string Authentication="CentralAuth.PlayerAuthenticationManager", Channel="EncryptedChannelManager",
        RateLimit="Security.PlayerRateLimitHandler";
    const string CommandData="RemoteAdmin.QueryProcessor/CommandData";
    // Declaration and generated registration metadata only. Never read service instance values.
    static readonly HashSet<string> Services = new(StringComparer.Ordinal)
    { Authentication, Channel, RateLimit, "ServerRoles", "RemoteAdmin.QueryProcessor", "GameConsoleTransmission", "CheaterReport", "VersionCheck", "PlayerIpOverride" };
    const string ItemId="InventorySystem.Items.Identifiers.ItemIdentifier";
    const string Toy="AdminToys.", ToyBase=Toy+"AdminToyBase", Chamber=Inter+"ElevatorChamber";
    const string Items="InventorySystem.Items.", PickupBase=Items+"Pickups.ItemPickupBase",
        Collision=Items+"Pickups.CollisionDetectionPickup", Projectile=Items+"ThrowableProjectiles.",
        Thrown=Projectile+"ThrownProjectile", Timed=Projectile+"TimeGrenade", Effect=Projectile+"EffectGrenade",
        Flyby=Projectile+"FlybyDetectorProjectile", Trajectory=Projectile+"SingleTrajectoryProjectile",
        PickupInfo=Items+"Pickups.PickupSyncInfo", Segment="System.ArraySegment`1<System.Byte>";
    const string ConfigSync = "ServerConfigSynchronizer";
    static readonly string[] Records = [ConfigSync+"/AmmoLimit", ConfigSync+"/PredefinedBanTemplate", "RoundSummary/SumInfo_ClassList", ItemId, CommandData];
    static readonly Dictionary<string,(string Name,string[] Arguments)[]> Collections = new(StringComparer.Ordinal)
    {
        ["PlayerEffectsController"]=[("_syncEffectsIntensity",["System.Byte"])],
        [ConfigSync]=[("CategoryLimits",["System.SByte"]),("AmmoLimitsSync",[Records[0]]),
            ("RemoteAdminPredefinedBanTemplates",[Records[1]])],
        [PickupBase]=[("PhysicsModuleSyncData",["System.Byte"])],
        [Toy+"InvisibleInteractableToy"]=[("_playerInteractionDuration",["System.UInt32","System.Single"])],
        [Toy+"TextToy"]=[("Arguments",["System.String"])]
    };
    static readonly HashSet<string> Enums = new(StringComparer.Ordinal)
    { Flags, Faction, "ServerRoles/BadgePreferences", "ServerRoles/BadgeVisibilityPreferences", "PlayerInfoArea", "UnityEngine.KeyCode", "Broadcast/BroadcastFlags", "UnityEngine.LightType", "UnityEngine.LightShadows", "UnityEngine.LightShape", Inter+"ElevatorGroup", Toy+"PrimitiveToyType", Toy+"PrimitiveFlags", Toy+"InvisibleInteractableToy/ColliderShape", Items+"Usables.Scp330.CandyKindID", Items+"Jailbird.JailbirdWearState", "RoundSummary/LeadingTeam", "InventorySystem.Items.ItemType", "LightContainmentZoneDecontamination.DecontaminationStatus", "TeslaGate/TriggerReason", Phone+"/PhoneState", "Scp914.Scp914KnobSetting", "LightContainmentZoneDecontamination.AnnouncementType" };
    static readonly Dictionary<string,(string Writer,string[] Fields)> Blittable = new(StringComparer.Ordinal)
    { ["UnityEngine.Vector3"]=("WriteVector3",["x","y","z"]), ["UnityEngine.Quaternion"]=("WriteQuaternion",["x","y","z","w"]),
      [Color]=("WriteColor",["r","g","b","a"]), [Vector2]=("WriteVector2",["x","y"]) };
    // Observed PB2 room, level2, and resource behaviour types plus
    // declared parents. These are type memberships, not proof of complete attached components.
    static readonly Dictionary<string,string> Bases = new(StringComparer.Ordinal)
    {
        [Authentication]=Network, [Channel]=Network, [RateLimit]=Network,
        ["ServerRoles"]=Network, ["RemoteAdmin.QueryProcessor"]=Network, ["GameConsoleTransmission"]=Network,
        ["CheaterReport"]=Network, ["VersionCheck"]=Network, ["PlayerIpOverride"]=Network,
        ["CharacterClassManager"]=Network, ["PlayerEffectsController"]=Network, ["NicknameSync"]=Network,
        ["Hints.HintDisplay"]=Network, ["AmbientSoundPlayer"]=Network, ["BloodDrawer"]=Network,
        ["Broadcast"]=Network, ["ServerTime"]=Network, ["ReferenceHub"]=Network, ["AspectRatioSync"]=Network,
        ["Interactables.InteractionCoordinator"]=Network, ["InventorySystem.Inventory"]=Network,
        ["InventorySystem.Searching.SearchCoordinator"]=Network, ["PlayerStatsSystem.PlayerStats"]=Network,
        ["PlayerRoles.PlayerRoleManager"]=Network,
        ["SqueakSpawner"]=Network,
        [Toy+"Scp079CameraToy"]=ToyBase, [Toy+"LightSourceToy"]=ToyBase, [Toy+"ShootingTarget"]=ToyBase,
        ["Hazards.TantrumEnvironmentalHazard"]="Hazards.TemporaryHazard",
        ["PlayerRoles.PlayableScps.Scp939.Scp939AmnesticCloudInstance"]="Hazards.TemporaryHazard",
        [BasicRagdoll]=Network, [DynamicRagdoll]=BasicRagdoll, ["PlayerRoles.Ragdolls.AutoHumanRagdoll"]=DynamicRagdoll,
        ["PlayerRoles.PlayableScps.Scp3114.Scp3114Ragdoll"]=DynamicRagdoll,
        ["PlayerRoles.PlayableScps.Scp1507.Scp1507Ragdoll"]=DynamicRagdoll,
        ["PlayerRoles.FirstPersonControl.Spawnpoints.SpawnSequences.NtfHelicopter.HelicopterSequenceSpawner"]=
            "PlayerRoles.FirstPersonControl.Spawnpoints.SpawnSequences.SpawnSequenceHandlerBase",
        [ToyBase]=Network, [Toy+"WaypointToy"]=ToyBase, [Toy+"TextToy"]=ToyBase,
        [Toy+"CapybaraToy"]=ToyBase, [Toy+"SpeakerToy"]=ToyBase, [Toy+"PrimitiveObjectToy"]=ToyBase,
        [Toy+"InvisibleInteractableToy"]=ToyBase, [Toy+"SpawnableCullingParent"]=Network,
        [Chamber]=Network, [Inter+"StandardElevatorChamber"]=Chamber, [Inter+"DiagonalCargoElevatorChamber"]=Chamber,
        [Inter+"MiniwaveElevatorChamber"]=Inter+"StandardElevatorChamber", [Inter+"ElevatorSquish"]=Network,
        ["MapGeneration.Distributors.ExperimentalWeaponLocker"]="MapGeneration.Distributors.Locker",
        ["MapGeneration.Distributors.PedestalScpLocker"]="MapGeneration.Distributors.Locker",
        ["MapGeneration.RoomConnectors.SpawnableClutterConnector"]="MapGeneration.RoomConnectors.SpawnableRoomConnector",
        ["BlastDoor"]=Network, ["Hazards.EnvironmentalHazard"]=Network,
        ["Hazards.SinkholeEnvironmentalHazard"]="Hazards.EnvironmentalHazard",
        ["Hazards.TemporaryHazard"]="Hazards.EnvironmentalHazard",
        [PickupBase]=Network, [Collision]=PickupBase, [Items+"Armor.BodyArmorPickup"]=PickupBase,
        [Items+"Firearms.Ammo.AmmoPickup"]=PickupBase, [Items+"Firearms.FirearmPickup"]=Collision,
        [Items+"MicroHID.MicroHIDPickup"]=Collision, [Items+"Keycards.KeycardPickup"]=Collision,
        [Items+"Radio.RadioPickup"]=Collision, [Items+"Jailbird.JailbirdPickup"]=Collision,
        [Items+"Scp1509.Scp1509Pickup"]=Collision, [Items+"Usables.Scp330.Scp330Pickup"]=Collision,
        [Items+"Usables.Scp1576.Scp1576Pickup"]=Collision, [Items+"Usables.Scp244.Scp244DeployablePickup"]=Collision,
        [Thrown]=Collision, [Timed]=Thrown, [Effect]=Timed, [Trajectory]=Thrown, [Flyby]=Trajectory,
        [Projectile+"TimedGrenadePickup"]=Collision, [Projectile+"Scp018Projectile"]=Timed,
        [Projectile+"Scp2176Projectile"]=Effect, [Projectile+"ExplosionGrenade"]=Effect,
        [Projectile+"FlashbangGrenade"]=Effect, [Projectile+"SnowballProjectile"]=Flyby,
        [Projectile+"Scp2536Projectile"]=Flyby,
        [Door]=Network, [Generator]=GeneratorBase, [GeneratorBase]=Structure, [Structure]=Network,
        [Basic]=Door, [Inter+"BreakableDoor"]=Basic, [Checkpoint]=Door, [Pryable]=Basic, [Elevator]=Basic,
        [Inter+"BasicNonInteractableDoor"]=Basic, [Inter+"DiagonalCargoElevatorDoor"]=Elevator,
        [Inter+"DummyDoor"]=Door, [Airlock]=Network, ["MapGeneration.Spawnables.BreakableGlass"]=Network,
        [AudioLog]=Network, ["RoomLightController"]=Network, [Workstation]=Network, [Phone]=Network, [Scp914]=Network, [Bowl]=Network,
        ["MapGeneration.Decoration.EnvironmentalAlarmSync"]=Network, ["Hazards.BarbedWireHazard"]=Network,
        ["PlayerRoles.FirstPersonControl.Spawnpoints.SpawnSequences.NtfHelicopter.HelicopterSequenceAnimator"]=Network,
        ["AlphaWarheadNukesitePanel"]=Network, ["AlphaWarheadActivationPanel"]=Network,
        ["AlphaWarheadOutsitePanel"]=Network, ["PlayerRoles.Voice.IntercomDisplay"]=Network,
        ["PlayerRoles.Voice.Intercom"]=Network, ["TeslaGate"]=Network, ["Hazards.MetalGateHazard"]=Network,
        ["MapGeneration.RoomConnectors.SpawnableRoomConnector"]=Network,
        ["MapGeneration.RoomConnectors.WallableSmallNodeRoomConnector"]="MapGeneration.RoomConnectors.SpawnableRoomConnector",
        ["PocketDimensionTeleport"]=Network, ["MapGeneration.Distributors.BaseLocker"]=Structure,
        ["MapGeneration.Distributors.Locker"]="MapGeneration.Distributors.BaseLocker",
        ["InventorySystem.Items.MicroHID.MicroHIDPedestal"]="MapGeneration.Distributors.Locker",
        ["EscapeBarrier"]=Network, [Inter+"EmergencyDoorRelease"]=Network,
        ["AlphaWarheadController"]=Network, ["RoundSummary"]=Network,
        ["PlayerRoles.PlayableScps.Trackers.LastHumanTracker"]=Network, [ConfigSync]=Network, ["GameCore.RoundStart"]=Network, ["TeslaGateController"]=Network,
        ["LightContainmentZoneDecontamination.DecontaminationController"]=Network,

        ["MapGeneration.Distributors.PersonnelLocker"]="MapGeneration.Distributors.BaseLocker",
        ["MapGeneration.Distributors.Scp079Generator"]=GeneratorBase,
        ["PlayerRoles.FirstPersonControl.Spawnpoints.SpawnSequences.SpawnSequenceHandlerBase"]=Network,
        ["PlayerRoles.FirstPersonControl.Spawnpoints.SpawnSequences.ElevatorSpawnSequenceHandler"]=
            "PlayerRoles.FirstPersonControl.Spawnpoints.SpawnSequences.SpawnSequenceHandlerBase"
    };
    static readonly HashSet<string> Rpcs = new(StringComparer.Ordinal)
    {
        "System.Void "+Authentication+"::RpcRequestAuthentication(System.String,System.String)",
        "System.Void "+Authentication+"::TargetSetRealId(Mirror.NetworkConnection,System.String)",
        "System.Void "+Authentication+"::CmdHandlePasswordAuthentication(System.String,System.Byte[],System.String)",
        "System.Void "+Authentication+"::RpcFinishExchange(System.String,System.Byte[])",
        "System.Void "+Authentication+"::RpcAnimateInvalidPassword()",
        "System.Void CheaterReport::CmdReport(System.UInt32,System.String,System.Byte[],System.Boolean)",
        "System.Void VersionCheck::TargetCheckVersion(Mirror.NetworkConnection,System.Byte,System.Byte,System.Byte)",
        "System.Void VersionCheck::TargetCheckExactVersion(Mirror.NetworkConnection,System.String)",
        "System.Void ServerRoles::TargetSetHiddenRole(Mirror.NetworkConnection,System.String)",
        "System.Void ServerRoles::RpcResetFixed()",
        "System.Void ServerRoles::CmdSetLocalTagPreferences(ServerRoles/BadgePreferences,ServerRoles/BadgeVisibilityPreferences,ServerRoles/BadgeVisibilityPreferences,System.Boolean)",
        "System.Void ServerRoles::TargetSetRemoteAdmin(System.Boolean)",
        "System.Void RemoteAdmin.QueryProcessor::TargetUpdateCommandList("+CommandData+"[])",
        "System.Void RemoteAdmin.QueryProcessor::TargetSyncGameplayData(Mirror.NetworkConnection,System.Boolean)",
        "System.Void CharacterClassManager::TargetChangeCmdBinding(UnityEngine.KeyCode,System.String)",
        "System.Void CharacterClassManager::RpcRoundStarted()",
        "System.Void PlayerEffectsController::TargetRpcReceivePulse(Mirror.NetworkConnection,System.Byte)",
        "System.Void NicknameSync::CmdSetNick(System.String)",
        "System.Void AmbientSoundPlayer::RpcPlaySound(System.Int32)",
        "System.Void Broadcast::TargetAddElement(Mirror.NetworkConnection,System.String,System.UInt16,Broadcast/BroadcastFlags)",
        "System.Void Broadcast::RpcAddElement(System.String,System.UInt16,Broadcast/BroadcastFlags)",
        "System.Void Broadcast::TargetClearElements(Mirror.NetworkConnection)",
        "System.Void Broadcast::RpcClearElements()",
        "System.Void AspectRatioSync::CmdSetAspectRatio(System.Single)",
        "System.Void Interactables.InteractionCoordinator::CmdServerInteract(Mirror.NetworkIdentity,System.Byte)",
        "System.Void InventorySystem.Inventory::TargetRefreshItems("+ItemId+"[])",
        "System.Void InventorySystem.Inventory::TargetRefreshAmmo(System.Byte[],System.UInt16[])",
        "System.Void InventorySystem.Inventory::CmdSelectItem(System.UInt16)",
        "System.Void InventorySystem.Inventory::CmdConfirmAcquisition(System.UInt16[])",
        "System.Void InventorySystem.Inventory::CmdDropItem(System.UInt16,System.Boolean)",
        "System.Void InventorySystem.Inventory::CmdDropAmmo(System.Byte,System.UInt16)",
        "System.Void SqueakSpawner::TargetHitMouse(Mirror.NetworkConnection)",
        TargetData, "System.Void AdminToys.ShootingTarget::RpcSendInfo(System.Int32,System.Int32)",
        "System.Void Hazards.TantrumEnvironmentalHazard::RpcDespawn(System.Boolean)",
        "System.Void PlayerRoles.PlayableScps.Scp939.Scp939AmnesticCloudInstance::RpcPlayCreateSound()",
        "System.Void PlayerRoles.Ragdolls.BasicRagdoll::ClientFreezeRpc()",
        "System.Void PlayerRoles.FirstPersonControl.Spawnpoints.SpawnSequences.NtfHelicopter.HelicopterSequenceSpawner::RpcDeployPlayerDummy(ReferenceHub,System.Byte,System.Byte)",
        "System.Void PlayerRoles.FirstPersonControl.Spawnpoints.SpawnSequences.NtfHelicopter.HelicopterSequenceSpawner::RpcCleanupRemainingDummies()",
        "System.Void "+ToyBase+"::RpcChangeParent(System.UInt32)",
        "System.Void "+Chamber+"::ServerSetDestinationInstantly(System.Int32)",
        "System.Void "+Inter+"ElevatorSquish::PlaySquishSound(UnityEngine.Vector3)",
        "System.Void "+PickupBase+"::SendPhysicsModuleRpc("+Segment+")",
        "System.Void "+Projectile+"Scp018Projectile::SendPhysicsModuleRpc("+Segment+")",
        "System.Void "+Projectile+"Scp018Projectile::RpcPlayBounce(System.Single)",
        "System.Void "+Projectile+"Scp2176Projectile::RpcMakeSound()",
        "System.Void "+Flyby+"::RpcStopProjectile()", "System.Void "+Projectile+"SnowballProjectile::RpcBonk()",
        "System.Void AlphaWarheadController::RpcDetonate(System.Boolean)",
        "System.Void RoundSummary::RpcShowRoundSummary(RoundSummary/SumInfo_ClassList,RoundSummary/SumInfo_ClassList,RoundSummary/LeadingTeam,System.Int32,System.Int32,System.Int32,System.Int32,System.Int32)",
        "System.Void RoundSummary::RpcHideRoundSummary()", "System.Void RoundSummary::RpcDimScreen()",
        "System.Void RoundSummary::RpcUndimScreen()",
        "System.Void "+GeneratorBase+"::RpcDenied("+Flags+")",
        "System.Void "+Basic+"::RpcPlayBeepSound()", "System.Void "+Basic+"::PlayDeniedButtonAnims("+Flags+")",
        "System.Void "+Checkpoint+"::RpcPlayWarningSound()", "System.Void "+Checkpoint+"::RpcPlayDeniedBeep()",
        "System.Void "+Checkpoint+"::PlayDeniedButtonAnims("+Flags+")", "System.Void "+Pryable+"::RpcPryGate()",
        "System.Void "+Airlock+"::RpcAlarm()", "System.Void "+AudioLog+"::RpcPlayLog(System.Single)",
        "System.Void "+Scp914+"::RpcPlaySound(System.Byte)", "System.Void "+Bowl+"::RpcMakeSound()",
        "System.Void AlphaWarheadActivationPanel::RpcGranted()",
        "System.Void AlphaWarheadActivationPanel::RpcDenied("+Flags+")",
        "System.Void AlphaWarheadActivationPanel::RpcReset()",
        "System.Void TeslaGate::RpcDoIdle()", "System.Void TeslaGate::RpcDoneIdling()",
        "System.Void TeslaGate::RpcPlayAnimation(TeslaGate/TriggerReason)",
        "System.Void TeslaGate::RpcInstantBurst(TeslaGate/TriggerReason)",
        "System.Void PlayerRoles.Voice.Intercom::RpcPlayClip(System.Boolean)",
        "System.Void Hazards.MetalGateHazard::RpcTriggerAlarm()",
        "System.Void MapGeneration.Distributors.Locker::RpcPlayDenied(System.Byte,"+Flags+")",
        "System.Void "+Inter+"EmergencyDoorRelease::RpcTriggerClick()"
    };
    static string[] QualifyLayout(string type, ModuleDefinition unity,ModuleDefinition mirror, MethodReference registration)
    {
        var layout=Blittable[type];var t=Type(unity,type);var members=t.Fields.Where(f=>!f.IsStatic).ToArray();
        Check(t.IsValueType && t.IsSequentialLayout && t.PackingSize<=0 && t.ClassSize<=0
            && members.Select(f=>f.Name).SequenceEqual(layout.Fields)
            && members.All(f=>f.IsPublic && f.FieldType.FullName=="System.Single"),"unqualified value layout: "+type);
        var w=Type(mirror,"Mirror.NetworkWriterExtensions").Methods.Single(m=>m.FullName==registration.FullName);
        var body=w.Body.Instructions.Where(i=>i.OpCode!=OpCodes.Nop).ToArray();
        Check(body.Select(i=>i.OpCode).SequenceEqual(new[]{ OpCodes.Ldarg_0,OpCodes.Ldarg_1,OpCodes.Callvirt,OpCodes.Ret })
            && body[2].Operand is GenericInstanceMethod g && g.Name=="WriteBlittable" && g.DeclaringType.FullName=="Mirror.NetworkWriter"
            && g.GenericArguments.Count==1 && g.GenericArguments[0].FullName==type && registration.Name==layout.Writer,
            "unqualified registered value writer: "+type);
        return members.Select(f=>f.Name+":"+f.FieldType.FullName).ToArray();
    }
}
