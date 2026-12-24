// Derived from wire.json; edit the contract, not this file.
using System.Runtime.InteropServices;

namespace SLForge.Greenfield.Wire;

internal static class WireProof
{
    internal const int SealedEmptyRoster = 0x53454D50;
}

internal enum DecisionStatus : int
{
    Ok = 0,
    InvalidInput = 1,
    HostError = 2,
}

internal enum InterestStatus : int
{
    Ok = 0,
    UnknownOwner = 1,
    InvalidArgument = 3,
}

internal enum NotificationStatus : int
{
    Ok = 0,
    InvalidInput = 1,
    HostError = 2,
}

internal enum ReadStatus : int
{
    Ok = 0,
    ContextRejected = 1,
    Unavailable = 2,
    InvalidArgument = 3,
    BufferTooSmall = 4,
    HostError = 5,
}

[StructLayout(LayoutKind.Explicit, Size = 40)]
internal struct AdminToyInteractedPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal uint ToyNetId;
    [FieldOffset(28)] internal int ColliderId;
    [FieldOffset(32)] internal int Permitted;
    [FieldOffset(36)] internal int Destroyed;
}

[StructLayout(LayoutKind.Explicit, Size = 96)]
internal struct AfterDamagePostV1
{
    [FieldOffset(0)] internal ulong DamageId;
    [FieldOffset(8)] internal ulong VictimIncarnation;
    [FieldOffset(16)] internal ulong AttackerIncarnation;
    [FieldOffset(24)] internal int Victim;
    [FieldOffset(28)] internal uint VictimNetId;
    [FieldOffset(32)] internal int VictimPlayerId;
    [FieldOffset(36)] internal int Attacker;
    [FieldOffset(40)] internal uint AttackerNetId;
    [FieldOffset(44)] internal int AttackerPlayerId;
    [FieldOffset(48)] internal int HasAttacker;
    [FieldOffset(52)] internal int KindTag;
    [FieldOffset(56)] internal int Translation;
    [FieldOffset(60)] internal int Killed;
    [FieldOffset(64)] internal int Reserved;
    [FieldOffset(72)] internal double OriginalAmount;
    [FieldOffset(80)] internal double AppliedAmount;
    [FieldOffset(88)] internal ulong VictimRevision;
}

[StructLayout(LayoutKind.Explicit, Size = 40)]
internal struct AttachmentChangedPostV1
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(12)] internal uint Reserved;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal uint Serial;
    [FieldOffset(28)] internal int ItemType;
    [FieldOffset(32)] internal uint OldCode;
    [FieldOffset(36)] internal uint NewCode;
}

[StructLayout(LayoutKind.Explicit, Size = 4)]
internal struct AudioLogPlaybackStartedPostV1
{
    [FieldOffset(0)] internal uint AudioLogNetId;
}

[StructLayout(LayoutKind.Explicit, Size = 64)]
internal struct BeforeDamageInput
{
    [FieldOffset(0)] internal ulong VictimIncarnation;
    [FieldOffset(8)] internal ulong AttackerIncarnation;
    [FieldOffset(16)] internal int Victim;
    [FieldOffset(20)] internal uint VictimNetId;
    [FieldOffset(24)] internal int VictimPlayerId;
    [FieldOffset(28)] internal int Attacker;
    [FieldOffset(32)] internal uint AttackerNetId;
    [FieldOffset(36)] internal int AttackerPlayerId;
    [FieldOffset(40)] internal int HasAttacker;
    [FieldOffset(44)] internal int KindTag;
    [FieldOffset(48)] internal int Translation;
    [FieldOffset(52)] internal int VictimRole;
    [FieldOffset(56)] internal int VictimIsScp;
    [FieldOffset(60)] internal int VictimGodMode;
}

[StructLayout(LayoutKind.Explicit, Size = 72)]
internal struct BeforeDamageInputV2
{
    [FieldOffset(0)] internal ulong VictimIncarnation;
    [FieldOffset(8)] internal ulong AttackerIncarnation;
    [FieldOffset(16)] internal int Victim;
    [FieldOffset(20)] internal uint VictimNetId;
    [FieldOffset(24)] internal int VictimPlayerId;
    [FieldOffset(28)] internal int Attacker;
    [FieldOffset(32)] internal uint AttackerNetId;
    [FieldOffset(36)] internal int AttackerPlayerId;
    [FieldOffset(40)] internal int HasAttacker;
    [FieldOffset(44)] internal int KindTag;
    [FieldOffset(48)] internal int Translation;
    [FieldOffset(52)] internal int VictimRole;
    [FieldOffset(56)] internal int VictimIsScp;
    [FieldOffset(60)] internal int VictimGodMode;
    [FieldOffset(64)] internal ulong DamageId;
}

[StructLayout(LayoutKind.Explicit, Size = 16)]
internal struct BeforeDamageProposal
{
    [FieldOffset(0)] internal double Damage;
    [FieldOffset(8)] internal int Cancelled;
}

[StructLayout(LayoutKind.Explicit, Size = 12)]
internal struct BeforeRoleChangeProposal
{
    [FieldOffset(0)] internal int NewRole;
    [FieldOffset(4)] internal uint SpawnFlags;
    [FieldOffset(8)] internal int Cancelled;
}

[StructLayout(LayoutKind.Explicit, Size = 16)]
internal struct CassieAnnouncementQueuedPostV1
{
    [FieldOffset(0)] internal uint ContentBytes;
    [FieldOffset(4)] internal int Background;
    [FieldOffset(8)] internal int SubtitlesMode;
    [FieldOffset(12)] internal float Priority;
}

[StructLayout(LayoutKind.Explicit, Size = 24)]
internal struct CommandSenderRow
{
    [FieldOffset(0)] internal EntityHandle Handle;
    [FieldOffset(8)] internal uint NetId;
    [FieldOffset(12)] internal int PlayerId;
    [FieldOffset(16)] internal ulong Incarnation;
}

[StructLayout(LayoutKind.Explicit, Size = 4)]
internal struct ConnectionOpeningInput
{
    [FieldOffset(0)] internal int ConnectionId;
}

[StructLayout(LayoutKind.Explicit, Size = 4)]
internal struct ConnectionOpeningProposal
{
    [FieldOffset(0)] internal int Cancelled;
}

[StructLayout(LayoutKind.Explicit, Size = 8)]
internal struct ConnectionStateV1
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint Reserved;
}

[StructLayout(LayoutKind.Explicit, Size = 48)]
internal struct CustomEffectPostV1
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(12)] internal uint Reserved;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal ulong InstanceGeneration;
    [FieldOffset(32)] internal float Intensity;
    [FieldOffset(36)] internal float Remaining;
    [FieldOffset(40)] internal int Cause;
    [FieldOffset(44)] internal uint TypeBytes;
}

[StructLayout(LayoutKind.Explicit, Size = 16)]
internal struct CustomEffectProposal
{
    [FieldOffset(0)] internal float Intensity;
    [FieldOffset(4)] internal float Duration;
    [FieldOffset(8)] internal float HealPerSec;
    [FieldOffset(12)] internal int Cancelled;
}

[StructLayout(LayoutKind.Explicit, Size = 40)]
internal struct DoorInteracted
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal uint DoorNetId;
    [FieldOffset(28)] internal int ColliderId;
    [FieldOffset(32)] internal int Opened;
}

[StructLayout(LayoutKind.Explicit, Size = 44)]
internal struct DoorRow
{
    [FieldOffset(0)] internal EntityHandle Handle;
    [FieldOffset(8)] internal uint Component;
    [FieldOffset(12)] internal int Room;
    [FieldOffset(16)] internal int TargetOpen;
    [FieldOffset(20)] internal uint Locks;
    [FieldOffset(24)] internal int CardRequired;
    [FieldOffset(28)] internal int Damageable;
    [FieldOffset(32)] internal Vec3f Position;
}

[StructLayout(LayoutKind.Explicit, Size = 40)]
internal struct DryFiredPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal uint Serial;
    [FieldOffset(28)] internal int ItemType;
    [FieldOffset(32)] internal uint ReservedTail;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct ElevatorUsed
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal uint ElevatorNetId;
    [FieldOffset(28)] internal int ColliderId;
}

[StructLayout(LayoutKind.Explicit, Size = 8)]
internal struct EntityHandle
{
    [FieldOffset(0)] internal uint Id;
    [FieldOffset(4)] internal uint Generation;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct FirearmAdsChanged
{
    [FieldOffset(0)] internal ulong Incarnation;
    [FieldOffset(8)] internal int Connection;
    [FieldOffset(12)] internal uint Net;
    [FieldOffset(16)] internal int Player;
    [FieldOffset(20)] internal int ItemType;
    [FieldOffset(24)] internal ushort Serial;
    [FieldOffset(26)] internal byte Aimed;
    [FieldOffset(27)] internal byte Reserved;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct GeneratorActivationStopped
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal uint GeneratorNetId;
    [FieldOffset(28)] internal int ViaCancelButton;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct GeneratorDoorToggled
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal uint GeneratorNetId;
    [FieldOffset(28)] internal int Opened;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct GeneratorEngaged
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal uint GeneratorNetId;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct GeneratorStarted
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal uint GeneratorNetId;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct GeneratorUnlocked
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal uint GeneratorNetId;
}

[StructLayout(LayoutKind.Explicit, Size = 40)]
internal struct GrenadeExplodedPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Attacker;
    [FieldOffset(24)] internal float PositionX;
    [FieldOffset(28)] internal float PositionY;
    [FieldOffset(32)] internal float PositionZ;
    [FieldOffset(36)] internal uint ReservedTail;
}

[StructLayout(LayoutKind.Explicit, Size = 48)]
internal struct HandcuffedPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Victim;
    [FieldOffset(24)] internal PlayerIdentityV1 Attacker;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct HandcuffsRemovedPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Victim;
    [FieldOffset(24)] internal int Cause;
    [FieldOffset(28)] internal uint ReservedTail;
}

[StructLayout(LayoutKind.Explicit, Size = 40)]
internal struct ItemDropped
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal uint Serial;
    [FieldOffset(28)] internal int ItemType;
    [FieldOffset(32)] internal uint PickupNetId;
    [FieldOffset(36)] internal int Reason;
}

[StructLayout(LayoutKind.Explicit, Size = 64)]
internal struct ItemPickedUp
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal uint Serial;
    [FieldOffset(28)] internal int ItemType;
    [FieldOffset(32)] internal uint PickupNetId;
    [FieldOffset(36)] internal uint PreviousSerial;
    [FieldOffset(40)] internal int PreviousType;
    [FieldOffset(44)] internal int Source;
    [FieldOffset(48)] internal int FromLocker;
    [FieldOffset(52)] internal int Reason;
    [FieldOffset(56)] internal int Cause;
}

[StructLayout(LayoutKind.Explicit, Size = 40)]
internal struct ItemRemovedPostV1
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(12)] internal uint Reserved;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal uint Serial;
    [FieldOffset(28)] internal int ItemType;
    [FieldOffset(32)] internal int Cause;
    [FieldOffset(36)] internal uint ReservedTail;
}

[StructLayout(LayoutKind.Explicit, Size = 40)]
internal struct ItemSelectedPostV1
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(12)] internal uint Reserved;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal uint Serial;
    [FieldOffset(28)] internal int ItemType;
    [FieldOffset(32)] internal uint PreviousSerial;
    [FieldOffset(36)] internal int PreviousType;
}

[StructLayout(LayoutKind.Explicit, Size = 56)]
internal struct ItemUseCompletedV1
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(12)] internal uint Reserved;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal uint Serial;
    [FieldOffset(28)] internal int ItemType;
    [FieldOffset(32)] internal ulong InstanceGeneration;
    [FieldOffset(40)] internal ulong TypeGeneration;
    [FieldOffset(48)] internal uint TypeBytes;
    [FieldOffset(52)] internal uint StateBytes;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct ItemUsePostV1
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(12)] internal uint Reserved;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal uint Serial;
    [FieldOffset(28)] internal int ItemType;
}

[StructLayout(LayoutKind.Explicit, Size = 40)]
internal struct JailbirdAttackedPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal uint Serial;
    [FieldOffset(28)] internal int Charged;
    [FieldOffset(32)] internal int HitPlayer;
    [FieldOffset(36)] internal float Damage;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct JailbirdExplodedPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal uint Serial;
    [FieldOffset(28)] internal uint ReservedTail;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct LandlineUsedPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal uint PhoneNetId;
    [FieldOffset(28)] internal int State;
}

[StructLayout(LayoutKind.Explicit, Size = 40)]
internal struct LockerToggled
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal uint LockerNetId;
    [FieldOffset(28)] internal uint Chamber;
    [FieldOffset(32)] internal int ColliderId;
    [FieldOffset(36)] internal int Opened;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct MicroHidExplodedPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal uint Serial;
    [FieldOffset(28)] internal uint ReservedTail;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct MicroHidWindDownPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal uint Serial;
    [FieldOffset(28)] internal float Readiness;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct MuteFlagsChangedPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal int Flags;
    [FieldOffset(28)] internal uint ReservedTail;
}

[StructLayout(LayoutKind.Explicit, Size = 52)]
internal struct PickupRow
{
    [FieldOffset(0)] internal EntityHandle Handle;
    [FieldOffset(8)] internal int ItemType;
    [FieldOffset(12)] internal uint Serial;
    [FieldOffset(16)] internal Vec3f Position;
    [FieldOffset(28)] internal Vec4f Rotation;
    [FieldOffset(44)] internal int Locked;
    [FieldOffset(48)] internal int SavedAmmo;
}

[StructLayout(LayoutKind.Explicit, Size = 72)]
internal struct PlayerDiedV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Victim;
    [FieldOffset(24)] internal PlayerIdentityV1 Attacker;
    [FieldOffset(48)] internal int HasAttacker;
    [FieldOffset(52)] internal int Kind;
    [FieldOffset(56)] internal int Translation;
    [FieldOffset(60)] internal uint Reserved;
    [FieldOffset(64)] internal double Damage;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct PlayerEscapedPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal int Scenario;
    [FieldOffset(28)] internal int NewRole;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct PlayerHealed
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal float Amount;
    [FieldOffset(28)] internal float HealthAfter;
}

[StructLayout(LayoutKind.Explicit, Size = 24)]
internal struct PlayerIdentityV1
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(12)] internal uint Reserved;
    [FieldOffset(16)] internal ulong Incarnation;
}

[StructLayout(LayoutKind.Explicit, Size = 48)]
internal struct PlayerTeleportedPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal float FromX;
    [FieldOffset(28)] internal float FromY;
    [FieldOffset(32)] internal float FromZ;
    [FieldOffset(36)] internal float ToX;
    [FieldOffset(40)] internal float ToY;
    [FieldOffset(44)] internal float ToZ;
}

[StructLayout(LayoutKind.Explicit, Size = 48)]
internal struct PocketCapturePostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Victim;
    [FieldOffset(24)] internal PlayerIdentityV1 Attacker;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct RadioToggledPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal ushort Serial;
    [FieldOffset(26)] internal byte Enabled;
    [FieldOffset(27)] internal byte Range;
    [FieldOffset(28)] internal uint ReservedTail;
}

[StructLayout(LayoutKind.Explicit, Size = 40)]
internal struct ReloadPostV1
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(12)] internal uint Reserved;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal uint Serial;
    [FieldOffset(28)] internal int ItemType;
    [FieldOffset(32)] internal int Unloading;
    [FieldOffset(36)] internal uint ReservedTail;
}

[StructLayout(LayoutKind.Explicit, Size = 40)]
internal struct RoleChangedV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal int PreviousRole;
    [FieldOffset(28)] internal int NewRole;
    [FieldOffset(32)] internal uint Flags;
    [FieldOffset(36)] internal int ReasonBytes;
}

[StructLayout(LayoutKind.Explicit, Size = 40)]
internal struct RoomRow
{
    [FieldOffset(0)] internal ulong WorldId;
    [FieldOffset(8)] internal uint Index;
    [FieldOffset(12)] internal int Name;
    [FieldOffset(16)] internal int Zone;
    [FieldOffset(20)] internal int HasLight;
    [FieldOffset(24)] internal Vec3f Position;
    [FieldOffset(36)] internal uint Reserved;
}

[StructLayout(LayoutKind.Explicit, Size = 16)]
internal struct RosterRow
{
    [FieldOffset(0)] internal EntityHandle Handle;
    [FieldOffset(8)] internal uint NetId;
    [FieldOffset(12)] internal int PlayerId;
}

[StructLayout(LayoutKind.Explicit, Size = 4)]
internal struct RoundEnded
{
    [FieldOffset(0)] internal int Winner;
}

[StructLayout(LayoutKind.Explicit, Size = 8)]
internal struct RoundRestartRequestedPostV1
{
    [FieldOffset(0)] internal int Automatic;
    [FieldOffset(4)] internal uint Reserved;
}

[StructLayout(LayoutKind.Explicit, Size = 4)]
internal struct RoundStarted
{
    [FieldOffset(0)] internal int PlayersSpawned;
}

[StructLayout(LayoutKind.Explicit, Size = 48)]
internal struct Scp049ResurrectionPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Doctor;
    [FieldOffset(24)] internal PlayerIdentityV1 Revived;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct Scp914Activated
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(12)] internal uint Reserved;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal int Setting;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct Scp914CycleCompleted
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(12)] internal uint Reserved;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal int Setting;
    [FieldOffset(28)] internal int Mode;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct Scp914ItemOutcomePostV1
{
    [FieldOffset(0)] internal ulong Scene;
    [FieldOffset(8)] internal uint Count;
    [FieldOffset(12)] internal uint RowSize;
    [FieldOffset(16)] internal int SourceItemType;
    [FieldOffset(20)] internal uint SourceNetId;
    [FieldOffset(24)] internal ushort SourceSerial;
    [FieldOffset(26)] internal byte SourceKind;
    [FieldOffset(27)] internal byte SourceWasHeld;
    [FieldOffset(28)] internal byte Setting;
    [FieldOffset(29)] internal byte Reserved0;
    [FieldOffset(30)] internal byte Reserved1;
    [FieldOffset(31)] internal byte Reserved2;
}

[StructLayout(LayoutKind.Explicit, Size = 28)]
internal struct Scp914ItemOutcomeRowV1
{
    [FieldOffset(0)] internal byte Kind;
    [FieldOffset(1)] internal byte Flags;
    [FieldOffset(2)] internal ushort Serial;
    [FieldOffset(4)] internal int ItemType;
    [FieldOffset(8)] internal uint NetId;
    [FieldOffset(12)] internal float X;
    [FieldOffset(16)] internal float Y;
    [FieldOffset(20)] internal float Z;
    [FieldOffset(24)] internal ushort Rounds;
    [FieldOffset(26)] internal ushort Reserved;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct Scp914KnobChanged
{
    [FieldOffset(0)] internal int ConnectionId;
    [FieldOffset(4)] internal uint NetId;
    [FieldOffset(8)] internal int PlayerId;
    [FieldOffset(12)] internal uint Reserved;
    [FieldOffset(16)] internal ulong Incarnation;
    [FieldOffset(24)] internal int Previous;
    [FieldOffset(28)] internal int Current;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct SessionAbilityUsedV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal int Role;
    [FieldOffset(28)] internal int AbilityIndex;
}

[StructLayout(LayoutKind.Explicit, Size = 8)]
internal struct SessionDecontaminationPhaseV1
{
    [FieldOffset(0)] internal int PhaseIndex;
    [FieldOffset(4)] internal float Elapsed;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct SessionTeslaShockedV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal uint GateNetId;
    [FieldOffset(28)] internal uint Reserved;
}

[StructLayout(LayoutKind.Explicit, Size = 40)]
internal struct ShotFiredPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal uint Serial;
    [FieldOffset(28)] internal int ItemType;
    [FieldOffset(32)] internal int AmmoType;
    [FieldOffset(36)] internal int Bullets;
}

[StructLayout(LayoutKind.Explicit, Size = 64)]
internal struct SpectatingTargetChangedPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Observer;
    [FieldOffset(24)] internal uint PreviousTargetNetId;
    [FieldOffset(28)] internal uint NewTargetNetId;
    [FieldOffset(32)] internal int NewTargetConnectionId;
    [FieldOffset(36)] internal int NewTargetPlayerId;
    [FieldOffset(40)] internal ulong NewTargetIncarnation;
    [FieldOffset(48)] internal int PreviousTargetConnectionId;
    [FieldOffset(52)] internal int PreviousTargetPlayerId;
    [FieldOffset(56)] internal ulong PreviousTargetIncarnation;
}

[StructLayout(LayoutKind.Explicit, Size = 40)]
internal struct StockEffectStateV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal int Intensity;
    [FieldOffset(28)] internal int Enabled;
    [FieldOffset(32)] internal int NameBytes;
    [FieldOffset(36)] internal uint Reserved;
}

[StructLayout(LayoutKind.Explicit, Size = 48)]
internal struct ThrowableThrownPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal uint Serial;
    [FieldOffset(28)] internal int ItemType;
    [FieldOffset(32)] internal uint ProjectileNetId;
    [FieldOffset(36)] internal int Full;
    [FieldOffset(40)] internal int Cooked;
    [FieldOffset(44)] internal uint ReservedTail;
}

[StructLayout(LayoutKind.Explicit, Size = 12)]
internal struct Vec3f
{
    [FieldOffset(0)] internal float X;
    [FieldOffset(4)] internal float Y;
    [FieldOffset(8)] internal float Z;
}

[StructLayout(LayoutKind.Explicit, Size = 16)]
internal struct Vec4f
{
    [FieldOffset(0)] internal float X;
    [FieldOffset(4)] internal float Y;
    [FieldOffset(8)] internal float Z;
    [FieldOffset(12)] internal float W;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct VoiceChannelChangedPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal int Channel;
    [FieldOffset(28)] internal uint ReservedTail;
}

[StructLayout(LayoutKind.Explicit, Size = 8)]
internal struct WaitingForPlayersEnteredV1
{
    [FieldOffset(0)] internal ulong SceneId;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct WarheadLeverPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal uint Panel;
    [FieldOffset(28)] internal int Enabled;
}

[StructLayout(LayoutKind.Explicit, Size = 4)]
internal struct WarheadStartedPostV1
{
    [FieldOffset(0)] internal int Automatic;
}

[StructLayout(LayoutKind.Explicit, Size = 32)]
internal struct WarheadUnlockPostV1
{
    [FieldOffset(0)] internal PlayerIdentityV1 Actor;
    [FieldOffset(24)] internal uint Panel;
    [FieldOffset(28)] internal uint ReservedTail;
}

[StructLayout(LayoutKind.Explicit, Size = 8)]
internal struct WaveSpawnedPostV1
{
    [FieldOffset(0)] internal int Wave;
    [FieldOffset(4)] internal int Spawned;
}

internal enum EventSlot : uint
{
    ItemPickedUp = 0,
    FirearmAdsChanged = 1,
    PlayerHealed = 2,
    ItemDropped = 5,
}

[StructLayout(LayoutKind.Sequential)]
internal unsafe struct Events
{
    internal uint Bytes;
    internal uint Major;
    internal delegate* unmanaged[Cdecl]<nint, ItemPickedUp*, int> ItemPickedUp;
    internal delegate* unmanaged[Cdecl]<nint, FirearmAdsChanged*, int> FirearmAdsChanged;
    internal delegate* unmanaged[Cdecl]<nint, PlayerHealed*, int> PlayerHealed;
    internal delegate* unmanaged[Cdecl]<nint, int> TrySealEmptyRoster;
    internal delegate* unmanaged[Cdecl]<nint, BeforeDamageInput*, BeforeDamageProposal*, int> BeforeDamage;
    internal delegate* unmanaged[Cdecl]<nint, ItemDropped*, int> ItemDropped;
    internal delegate* unmanaged[Cdecl]<nint, GeneratorStarted*, int> GeneratorStarted;
    internal delegate* unmanaged[Cdecl]<nint, GeneratorEngaged*, int> GeneratorEngaged;
    internal delegate* unmanaged[Cdecl]<nint, GeneratorUnlocked*, int> GeneratorUnlocked;
    internal delegate* unmanaged[Cdecl]<nint, GeneratorDoorToggled*, int> GeneratorDoorToggled;
    internal delegate* unmanaged[Cdecl]<nint, GeneratorActivationStopped*, int> GeneratorActivationStopped;
    internal delegate* unmanaged[Cdecl]<nint, DoorInteracted*, int> DoorInteracted;
    internal delegate* unmanaged[Cdecl]<nint, ElevatorUsed*, int> ElevatorUsed;
    internal delegate* unmanaged[Cdecl]<nint, LockerToggled*, int> LockerToggled;
    internal delegate* unmanaged[Cdecl]<nint, RoundStarted*, int> RoundStarted;
    internal delegate* unmanaged[Cdecl]<nint, RoundEnded*, int> RoundEnded;
    internal delegate* unmanaged[Cdecl]<nint, int> RoundRestarted;
    internal delegate* unmanaged[Cdecl]<nint, PlayerIdentityV1*, int> PlayerAdded;
    internal delegate* unmanaged[Cdecl]<nint, PlayerIdentityV1*, int> PlayerJoined;
    internal delegate* unmanaged[Cdecl]<nint, Scp914Activated*, int> Scp914Activated;
    internal delegate* unmanaged[Cdecl]<nint, Scp914KnobChanged*, int> Scp914KnobChanged;
    internal delegate* unmanaged[Cdecl]<nint, Scp914CycleCompleted*, int> Scp914CycleCompleted;
    internal delegate* unmanaged[Cdecl]<nint, ItemUsePostV1*, int> ItemUseStarted;
    internal delegate* unmanaged[Cdecl]<nint, ItemUsePostV1*, int> ItemUseActivated;
    internal delegate* unmanaged[Cdecl]<nint, ItemUsePostV1*, int> ItemUseCancelled;
    internal delegate* unmanaged[Cdecl]<nint, ReloadPostV1*, int> ReloadStarted;
    internal delegate* unmanaged[Cdecl]<nint, ReloadPostV1*, int> ReloadCompleted;
    internal delegate* unmanaged[Cdecl]<nint, ReloadPostV1*, int> ReloadCancelled;
    internal delegate* unmanaged[Cdecl]<nint, PocketCapturePostV1*, int> PocketDimensionCaptured;
    internal delegate* unmanaged[Cdecl]<nint, PlayerIdentityV1*, int> PocketDimensionEscaped;
    internal delegate* unmanaged[Cdecl]<nint, PlayerIdentityV1*, int> PocketDimensionFailed;
    internal delegate* unmanaged[Cdecl]<nint, ConnectionOpeningInput*, ConnectionOpeningProposal*, int> ConnectionOpening;
    internal delegate* unmanaged[Cdecl]<nint, ItemSelectedPostV1*, int> ItemSelected;
    internal delegate* unmanaged[Cdecl]<nint, ItemRemovedPostV1*, int> ItemRemoved;
    internal delegate* unmanaged[Cdecl]<nint, AttachmentChangedPostV1*, int> AttachmentChanged;
    internal delegate* unmanaged[Cdecl]<nint, ItemUseCompletedV1*, byte*, byte*, int> ItemUseCompleted;
    internal delegate* unmanaged[Cdecl]<nint, PlayerIdentityV1*, byte*, int, CustomEffectProposal*, int> BeforeCustomEffectApplied;
    internal delegate* unmanaged[Cdecl]<nint, WarheadStartedPostV1*, int> WarheadStarted;
    internal delegate* unmanaged[Cdecl]<nint, int> WarheadDetonated;
    internal delegate* unmanaged[Cdecl]<nint, PlayerIdentityV1*, int> WarheadCancelled;
    internal delegate* unmanaged[Cdecl]<nint, WarheadLeverPostV1*, int> WarheadLeverToggled;
    internal delegate* unmanaged[Cdecl]<nint, WarheadUnlockPostV1*, int> WarheadPanelUnlocked;
    internal delegate* unmanaged[Cdecl]<nint, PlayerIdentityV1*, int> IntercomUsageStarted;
    internal delegate* unmanaged[Cdecl]<nint, int> IntercomUsageEnded;
    internal delegate* unmanaged[Cdecl]<nint, CustomEffectPostV1*, byte*, int> CustomEffectApplied;
    internal delegate* unmanaged[Cdecl]<nint, CustomEffectPostV1*, byte*, int> CustomEffectRemoved;
    internal delegate* unmanaged[Cdecl]<nint, RoleChangedV1*, byte*, int> RoleChangeCompleted;
    internal delegate* unmanaged[Cdecl]<nint, PlayerDiedV1*, int> PlayerDied;
    internal delegate* unmanaged[Cdecl]<nint, HandcuffedPostV1*, int> PlayerHandcuffed;
    internal delegate* unmanaged[Cdecl]<nint, HandcuffsRemovedPostV1*, int> PlayerHandcuffsRemoved;
    internal delegate* unmanaged[Cdecl]<nint, StockEffectStateV1*, byte*, int> EffectStateChanged;
    internal delegate* unmanaged[Cdecl]<nint, ConnectionStateV1*, int> ConnectionOpened;
    internal delegate* unmanaged[Cdecl]<nint, ConnectionStateV1*, int> ConnectionClosed;
    internal delegate* unmanaged[Cdecl]<nint, PlayerIdentityV1*, int> PlayerLeaving;
    internal delegate* unmanaged[Cdecl]<nint, SessionAbilityUsedV1*, int> AbilityUsed;
    internal delegate* unmanaged[Cdecl]<nint, SessionTeslaShockedV1*, int> TeslaShocked;
    internal delegate* unmanaged[Cdecl]<nint, SessionDecontaminationPhaseV1*, int> DecontaminationPhaseChanged;
    internal delegate* unmanaged[Cdecl]<nint, PlayerEscapedPostV1*, int> PlayerEscaped;
    internal delegate* unmanaged[Cdecl]<nint, PlayerTeleportedPostV1*, int> PlayerTeleported;
    internal delegate* unmanaged[Cdecl]<nint, WaveSpawnedPostV1*, int> WaveSpawned;
    internal delegate* unmanaged[Cdecl]<nint, RoundRestartRequestedPostV1*, int> RoundRestartRequested;
    internal delegate* unmanaged[Cdecl]<nint, WaitingForPlayersEnteredV1*, int> WaitingForPlayersEntered;
    internal delegate* unmanaged[Cdecl]<nint, VoiceChannelChangedPostV1*, int> VoiceChannelChanged;
    internal delegate* unmanaged[Cdecl]<nint, MuteFlagsChangedPostV1*, int> MuteFlagsChanged;
    internal delegate* unmanaged[Cdecl]<nint, PlayerIdentityV1*, int> VoiceStartedTransmitting;
    internal delegate* unmanaged[Cdecl]<nint, ShotFiredPostV1*, int> ShotFired;
    internal delegate* unmanaged[Cdecl]<nint, DryFiredPostV1*, int> DryFired;
    internal delegate* unmanaged[Cdecl]<nint, ThrowableThrownPostV1*, int> ThrowableThrown;
    internal delegate* unmanaged[Cdecl]<nint, GrenadeExplodedPostV1*, int> GrenadeExploded;
    internal delegate* unmanaged[Cdecl]<nint, LandlineUsedPostV1*, int> LandlineUsed;
    internal delegate* unmanaged[Cdecl]<nint, SpectatingTargetChangedPostV1*, int> SpectatingTargetChanged;
    internal delegate* unmanaged[Cdecl]<nint, PlayerIdentityV1*, int, byte*, int, BeforeRoleChangeProposal*, int> BeforeRoleChange;
    internal delegate* unmanaged[Cdecl]<nint, JailbirdAttackedPostV1*, int> JailbirdAttacked;
    internal delegate* unmanaged[Cdecl]<nint, JailbirdExplodedPostV1*, int> JailbirdExploded;
    internal delegate* unmanaged[Cdecl]<nint, MicroHidExplodedPostV1*, int> MicroHidExploded;
    internal delegate* unmanaged[Cdecl]<nint, MicroHidWindDownPostV1*, int> MicroHidWindDown;
    internal delegate* unmanaged[Cdecl]<nint, CassieAnnouncementQueuedPostV1*, byte*, int> CassieAnnouncementQueued;
    internal delegate* unmanaged[Cdecl]<nint, RadioToggledPostV1*, int> RadioToggled;
    internal delegate* unmanaged[Cdecl]<nint, Scp049ResurrectionPostV1*, int> Scp049ResurrectionCompleted;
    internal delegate* unmanaged[Cdecl]<nint, Scp914ItemOutcomePostV1*, Scp914ItemOutcomeRowV1*, int> Scp914ItemOutcome;
    internal delegate* unmanaged[Cdecl]<nint, AdminToyInteractedPostV1*, int> AdminToyInteracted;
    internal delegate* unmanaged[Cdecl]<nint, AudioLogPlaybackStartedPostV1*, int> AudioLogPlaybackStarted;
    internal delegate* unmanaged[Cdecl]<nint, CustomEffectPostV1*, byte*, int> CustomEffectTicked;
    internal delegate* unmanaged[Cdecl]<nint, BeforeDamageInputV2*, BeforeDamageProposal*, int> BeforeDamageWithId;
    internal delegate* unmanaged[Cdecl]<nint, AfterDamagePostV1*, int> AfterDamage;
    internal const uint ContractMajor = 1;
    internal readonly bool HasRequired => ItemPickedUp != null;
}

[StructLayout(LayoutKind.Sequential)]
internal unsafe struct Services
{
    internal uint Bytes;
    internal uint Major;
    internal delegate* unmanaged[Cdecl]<nint, EntityHandle, Vec3f*, int> TryGetEffectiveViewPosition;
    internal delegate* unmanaged[Cdecl]<nint, uint, ulong, int> SetEventInterestWord;
    internal delegate* unmanaged[Cdecl]<nint, RosterRow*, int, int*, int> ListPlayerRoster;
    internal delegate* unmanaged[Cdecl]<nint, RoomRow*, int, int*, int> ListRooms;
    internal delegate* unmanaged[Cdecl]<nint, DoorRow*, int, int*, int> ListDoors;
    internal delegate* unmanaged[Cdecl]<nint, PickupRow*, int, int*, int> ListPickups;
    internal delegate* unmanaged[Cdecl]<nint, int, ulong, CommandSenderRow*, int> ResolveCommandSender;
    internal const uint ContractMajor = 1;
    internal readonly bool HasRequired => true;
}
