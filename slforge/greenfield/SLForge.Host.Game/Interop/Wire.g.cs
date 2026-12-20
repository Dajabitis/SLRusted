// Derived from wire.json; edit the contract, not this file.
using System.Runtime.InteropServices;

namespace SLForge.Greenfield.Wire;

internal static class WireProof
{
    internal const int SealedEmptyRoster = 0x53454D50;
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

[StructLayout(LayoutKind.Explicit, Size = 12)]
internal struct Vec3f
{
    [FieldOffset(0)] internal float X;
    [FieldOffset(4)] internal float Y;
    [FieldOffset(8)] internal float Z;
}

internal enum EventSlot : uint
{
    ItemPickedUp = 0,
    FirearmAdsChanged = 1,
    PlayerHealed = 2,
    ItemDropped = 4,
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
    internal delegate* unmanaged[Cdecl]<nint, ItemDropped*, int> ItemDropped;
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
    internal const uint ContractMajor = 1;
    internal readonly bool HasRequired => true;
}
