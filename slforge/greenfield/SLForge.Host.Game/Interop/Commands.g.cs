// Derived from wire.json; edit the contract, not this file.
using System.Runtime.InteropServices;
namespace SLForge.Greenfield.Wire;
[StructLayout(LayoutKind.Sequential)]
public unsafe struct CommandRequest
{
    public byte* Name;
    public byte* Argv;
    public ulong Incarnation;
    public ulong Permissions;
    public uint NameBytes;
    public uint ArgvBytes;
    public int SenderKind;
    public int Connection;
}
[StructLayout(LayoutKind.Sequential)]
public unsafe struct CommandClaim
{
    public ulong Ticket;
    public uint PermissionBytes;
    public uint Policy;
}
[StructLayout(LayoutKind.Sequential)]
internal unsafe struct Commands
{
    internal uint Bytes, Major;
    internal delegate* unmanaged[Cdecl]<nint, CommandRequest*, CommandClaim*, byte*, uint, int> Query;
    internal delegate* unmanaged[Cdecl]<nint, ulong, uint, byte*, uint, uint*, int> Complete;
}
internal enum CommandStatus : int
{
    Ok = 0,
    Unclaimed = 1,
    Unavailable = 2,
    Invalid = 3,
    Busy = 4,
    Denied = 5,
    Stale = 6,
    ReplyTooLarge = 7,
    Internal = 8,
    Failed = 9,
}
