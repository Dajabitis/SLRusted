using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;

namespace SLForge.InProcess;

[StructLayout(LayoutKind.Sequential)]
public struct ProbeResult
{
    public int Size;
    public int ProcessId;
    public long NativeValue;
}

[StructLayout(LayoutKind.Sequential)]
public struct BenchmarkResult
{
    public int Size;
    public int Iterations;
    public long ElapsedTicks;
    public long Frequency;
    public long AllocatedBytes;
    public long LastValue;
}

[StructLayout(LayoutKind.Sequential)]
public struct DamageProbe
{
    public int Size;
    public int Victim;
    public float Damage;
    public int Cancelled;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativeDamage
{
    public int Victim;
    public int Attacker;
    public int HasAttacker;
    public int Cancelled;
    public double Damage;
    public int KindTag;
    public int Translation;
    public uint AttackerNetId;
    public int AttackerPlayerId;
    public ulong AttackerIncarnation;
    public uint VictimNetId;
    public int VictimPlayerId;
    public ulong VictimIncarnation;
    public int VictimRole;
    public int VictimIsScp;
    public int VictimGodMode;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativeConnectionOpening
{
    public int ConnectionId;
    public int Cancelled;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct NativeRoleChanged
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public int PreviousRole;
    public int NewRole;
    public uint Flags;
    public ulong Incarnation;
    public byte* ReasonPtr;
    public int ReasonLen;

    public string Reason => ReasonLen <= 0 || ReasonPtr == null ? string.Empty
        : new System.Text.UTF8Encoding(false, true).GetString(new ReadOnlySpan<byte>(ReasonPtr, ReasonLen));
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct NativePluginCommand
{
    public byte* NamePtr;
    public int NameLen;
    public byte* ArgsPtr;
    public int ArgsLen;
    public int SenderKind;
    public int ConnectionId;
    public ulong Incarnation;
    public int* Handled;
    public byte* ResponsePtr;
    public int ResponseCap;
    public int* ResponseLen;
    public ulong Permissions;
    public int Mode;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct NativeBeforeRoleChange
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public int PreviousRole;
    public int NewRole;
    public uint Flags;
    public ulong Incarnation;
    public byte* ReasonPtr;
    public int ReasonLen;
    public int Cancelled;

    public string Reason => ReasonLen <= 0 || ReasonPtr == null ? string.Empty
        : new System.Text.UTF8Encoding(false, true).GetString(new ReadOnlySpan<byte>(ReasonPtr, ReasonLen));
}

[StructLayout(LayoutKind.Sequential)]
public struct NativePlayerDied
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public ulong Incarnation;
    public int Attacker;
    public int HasAttacker;
    public int KindTag;
    public int Translation;
    public double Damage;
    public uint AttackerNetId;
    public int AttackerPlayerId;
    public ulong AttackerIncarnation;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativePlayerHealed
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public ulong Incarnation;
    public float Amount;
    public float HealthAfter;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct NativeEffectStateChanged
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public ulong Incarnation;
    public byte* NamePtr;
    public int NameLen;
    public int Intensity;
    public int Enabled;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativeItemEvent
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public ulong Incarnation;
    public uint Serial;
    public int ItemType;
    public uint PickupNetId;
    public uint PreviousSerial;
    public int PreviousType;
    public int Source;
    public int FromLocker;
    public int Reason;
    public int Cause;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct NativeConsumedCustomItem
{
    public ulong TypeGeneration;
    public ulong Generation;
    public byte* TypePtr;
    public byte* StatePtr;
    public int TypeLen;
    public int StateLen;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct NativeItemUse
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public ulong Incarnation;
    public uint Serial;
    public int ItemType;
    public NativeConsumedCustomItem* Custom;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativeShotFired
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public ulong Incarnation;
    public uint Serial;
    public int ItemType;
    public int AmmoType;
    public int Bullets;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativeAttachmentChanged
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public ulong Incarnation;
    public uint Serial;
    public int ItemType;
    public uint OldCode;
    public uint NewCode;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativeReloadEvent
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public ulong Incarnation;
    public uint Serial;
    public int ItemType;
    public int Unloading;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativeWorldEvent
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public ulong Incarnation;
    public uint TargetNetId;
    public int ColliderId;
    public uint Chamber;
    public int Opened;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativeRoundEvent
{
    public int PlayersSpawned;
    public int Winner;
    public int Wave;
    public int Spawned;
    public int Automatic;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativeDecontaminationPhase
{
    public int PhaseIndex;
    public float Elapsed;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativeAbilityUsed
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public ulong Incarnation;
    public int Role;
    public int AbilityIndex;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativePlayerEscaped
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public ulong Incarnation;
    public int Scenario;
    public int NewRole;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativePlayerTeleported
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public ulong Incarnation;
    public float FromX;
    public float FromY;
    public float FromZ;
    public float ToX;
    public float ToY;
    public float ToZ;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativePocketDimension
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public ulong Incarnation;
    public int AttackerConnectionId;
    public uint AttackerNetId;
    public int AttackerPlayerId;
    public ulong AttackerIncarnation;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativeThrowableThrown
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public ulong Incarnation;
    public uint Serial;
    public int ItemType;
    public uint ProjectileNetId;
    public int Full;
    public int Cooked;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct NativeCassieQueued
{
    public byte* ContentPtr;
    public int ContentLen;
    public int Background;
    public int SubtitlesMode;
    public float Priority;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativeSpectatingTargetChanged
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public ulong Incarnation;
    public uint PreviousTargetNetId;
    public uint NewTargetNetId;
    public int NewTargetConnectionId;
    public int NewTargetPlayerId;
    public ulong NewTargetIncarnation;
    public int PreviousTargetConnectionId;
    public int PreviousTargetPlayerId;
    public ulong PreviousTargetIncarnation;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativeGrenadeExploded
{
    public int AttackerConnectionId;
    public uint AttackerNetId;
    public int AttackerPlayerId;
    public ulong AttackerIncarnation;
    public float PositionX;
    public float PositionY;
    public float PositionZ;
}

[StructLayout(LayoutKind.Sequential)]
public struct NativeJailbirdAttacked
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public ulong Incarnation;
    public uint Serial;
    public int Charged;
    public int HitPlayer;
    public float Damage;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct NativeCustomEffectBefore
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public ulong Incarnation;
    public byte* TypePtr;
    public int TypeLen;
    public float Intensity;
    public float Duration;
    public float HealPerSec;
    public int Cancelled;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct NativeCustomEffect
{
    public int ConnectionId;
    public uint NetId;
    public int PlayerId;
    public ulong Incarnation;
    public byte* TypePtr;
    public int TypeLen;
    public ulong Generation;
    public float Intensity;
    public float Remaining;
    public int Cause;
}

[StructLayout(LayoutKind.Sequential)]
public unsafe struct ManagedServiceCallArgs
{
    public byte* ServicePtr;
    public int ServiceLen;
    public uint Version;
    public byte* MethodPtr;
    public int MethodLen;
    public byte* ArgsPtr;
    public int ArgsLen;
    public byte* OutPtr;
    public int OutLen;
    public int* OutWritten;
}

public static unsafe partial class EntryPoint
{
    static PluginManager? manager;
    static bool stopping;
    static readonly System.Text.UTF8Encoding StrictUtf8 = new(false, true);

    // The Native* callback structs are hand-mirrored against production.rs;
    // pin sizes and sentinel offsets so a same-size field swap on either side
    // fails host startup instead of silently corrupting event data.
    static EntryPoint()
    {
        static void Pin<T>(int size, params (string Field, int Offset)[] fields) where T : unmanaged
        {
            if (sizeof(T) != size)
                throw new InvalidOperationException($"Native ABI size mismatch for {typeof(T).Name}: {sizeof(T)} != {size}");
            foreach (var (field, offset) in fields)
            {
                int actual = (int)System.Runtime.InteropServices.Marshal.OffsetOf<T>(field);
                if (actual != offset)
                    throw new InvalidOperationException($"Native ABI offset mismatch for {typeof(T).Name}.{field}: {actual} != {offset}");
            }
        }
        Pin<NativeDamage>(80, ("Victim", 0), ("Attacker", 4), ("HasAttacker", 8), ("Cancelled", 12), ("Damage", 16), ("KindTag", 24), ("Translation", 28), ("AttackerNetId", 32), ("AttackerPlayerId", 36), ("AttackerIncarnation", 40), ("VictimNetId", 48), ("VictimPlayerId", 52), ("VictimIncarnation", 56), ("VictimRole", 64), ("VictimIsScp", 68), ("VictimGodMode", 72));
        Pin<NativePlayerDied>(64, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("Incarnation", 16), ("Attacker", 24), ("HasAttacker", 28), ("KindTag", 32), ("Translation", 36), ("Damage", 40), ("AttackerNetId", 48), ("AttackerPlayerId", 52), ("AttackerIncarnation", 56));
        Pin<NativePlayerHealed>(32, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("Incarnation", 16), ("Amount", 24), ("HealthAfter", 28));
        Pin<NativeItemEvent>(64, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("Incarnation", 16), ("Serial", 24), ("ItemType", 28), ("PickupNetId", 32), ("PreviousSerial", 36), ("PreviousType", 40), ("Source", 44), ("FromLocker", 48), ("Reason", 52), ("Cause", 56));
        Pin<NativeConsumedCustomItem>(40, ("TypeGeneration", 0), ("Generation", 8), ("TypePtr", 16), ("StatePtr", 24), ("TypeLen", 32), ("StateLen", 36));
        Pin<NativeItemUse>(40, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("Incarnation", 16), ("Serial", 24), ("ItemType", 28), ("Custom", 32));
        Pin<NativeShotFired>(40, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("Incarnation", 16), ("Serial", 24), ("ItemType", 28), ("AmmoType", 32), ("Bullets", 36));
        Pin<NativeAttachmentChanged>(40, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("Incarnation", 16), ("Serial", 24), ("ItemType", 28), ("OldCode", 32), ("NewCode", 36));
        Pin<NativeReloadEvent>(40, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("Incarnation", 16), ("Serial", 24), ("ItemType", 28), ("Unloading", 32));
        Pin<NativeWorldEvent>(40, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("Incarnation", 16), ("TargetNetId", 24), ("ColliderId", 28), ("Chamber", 32), ("Opened", 36));
        Pin<NativeRoundEvent>(20, ("PlayersSpawned", 0), ("Winner", 4), ("Wave", 8), ("Spawned", 12), ("Automatic", 16));
        Pin<NativeAbilityUsed>(32, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("Incarnation", 16), ("Role", 24), ("AbilityIndex", 28));
        Pin<NativeDecontaminationPhase>(8, ("PhaseIndex", 0), ("Elapsed", 4));
        Pin<NativePlayerEscaped>(32, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("Incarnation", 16), ("Scenario", 24), ("NewRole", 28));
        Pin<NativePlayerTeleported>(48, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("Incarnation", 16), ("FromX", 24), ("FromY", 28), ("FromZ", 32), ("ToX", 36), ("ToY", 40), ("ToZ", 44));
        Pin<NativeResurrectionIdentityV1>(24, ("Incarnation", 0), ("Connection", 8), ("Net", 12), ("Player", 16), ("Reserved", 20));
        Pin<NativeScp049ResurrectionV1>(48, ("Doctor", 0), ("Revived", 24));
        Pin<NativePocketDimension>(48, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("Incarnation", 16), ("AttackerConnectionId", 24), ("AttackerNetId", 28), ("AttackerPlayerId", 32), ("AttackerIncarnation", 40));
        Pin<NativeThrowableThrown>(48, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("Incarnation", 16), ("Serial", 24), ("ItemType", 28), ("ProjectileNetId", 32), ("Full", 36), ("Cooked", 40));
        Pin<NativeCassieQueued>(24, ("ContentPtr", 0), ("ContentLen", 8), ("Background", 12), ("SubtitlesMode", 16), ("Priority", 20));
        Pin<NativeCustomEffectBefore>(56, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("Incarnation", 16), ("TypePtr", 24), ("TypeLen", 32), ("Intensity", 36), ("Duration", 40), ("HealPerSec", 44), ("Cancelled", 48));
        Pin<NativeCustomEffect>(64, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("Incarnation", 16), ("TypePtr", 24), ("TypeLen", 32), ("Generation", 40), ("Intensity", 48), ("Remaining", 52), ("Cause", 56));
        Pin<NativeJailbirdAttacked>(40, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("Incarnation", 16), ("Serial", 24), ("Charged", 28), ("HitPlayer", 32), ("Damage", 36));
        Pin<NativeGrenadeExploded>(40, ("AttackerConnectionId", 0), ("AttackerNetId", 4), ("AttackerPlayerId", 8), ("AttackerIncarnation", 16), ("PositionX", 24), ("PositionY", 28), ("PositionZ", 32));
        Pin<NativeSpectatingTargetChanged>(64, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("Incarnation", 16), ("PreviousTargetNetId", 24), ("NewTargetNetId", 28), ("NewTargetConnectionId", 32), ("NewTargetPlayerId", 36), ("NewTargetIncarnation", 40), ("PreviousTargetConnectionId", 48), ("PreviousTargetPlayerId", 52), ("PreviousTargetIncarnation", 56));
        Pin<NativeEffectStateChanged>(48, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("Incarnation", 16), ("NamePtr", 24), ("NameLen", 32), ("Intensity", 36), ("Enabled", 40));
        Pin<NativeBeforeRoleChange>(48, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("PreviousRole", 12), ("NewRole", 16), ("Flags", 20), ("Incarnation", 24), ("ReasonPtr", 32), ("ReasonLen", 40), ("Cancelled", 44));
        Pin<NativeRoleChanged>(48, ("ConnectionId", 0), ("NetId", 4), ("PlayerId", 8), ("PreviousRole", 12), ("NewRole", 16), ("Flags", 20), ("Incarnation", 24), ("ReasonPtr", 32), ("ReasonLen", 40));
        Pin<NativeConnectionOpening>(8, ("ConnectionId", 0), ("Cancelled", 4));
    }

    static string Text(byte* text, int length)
    {
        if (text == null || length <= 0 || length > 32768) throw new ArgumentException("Invalid UTF-8 input");
        return StrictUtf8.GetString(new ReadOnlySpan<byte>(text, length));
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int StartHost()
    {
        try { if (stopping || manager is not null) return 1; SLForge.SDK.Plugin.NegotiatedService.Reset(); manager = new PluginManager(); return 0; }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int SetServiceDispatch(IntPtr call, IntPtr drain, IntPtr context)
    {
        try
        {
            SLForge.SDK.Plugin.SlForgeNative.Configure(call, drain, context);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int SetDamagePatchBridgeV1(uint schema, nuint bytes, IntPtr callback, nuint context)
    {
        try { return manager?.SetDamagePatchBridge(schema, bytes, callback, context) ?? 1; }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostDamagePatchV1(ulong token, float amount, float multiplier, float current, float* output)
    {
        try { return manager?.InvokeDamagePatch(token, amount, multiplier, current, output) ?? -1; }
        catch (Exception) { return -2; } // do not let an author exception cross the ABI
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int SetMedkitActivationBridgeV1(uint schema, nuint bytes, IntPtr callback, nuint context)
    {
        try { return manager?.SetMedkitActivationBridge(schema, bytes, callback, context) ?? 1; }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostMedkitActivationV1(
        ulong token, int connection, ulong incarnation, uint serial, float baseHeal, int baseCleanse)
    {
        try { return manager?.InvokeMedkitActivation(token, connection, incarnation, serial, baseHeal, baseCleanse) ?? -1; }
        catch (Exception) { return -2; } // Do not let a policy exception cross the ABI.
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int SetMedkitStartBridgeV1(uint schema, nuint bytes, IntPtr callback, nuint context)
    {
        try { return manager?.SetMedkitStartBridge(schema, bytes, callback, context) ?? 1; }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostMedkitStartV1(ulong token, int connection, ulong incarnation, uint serial, int bleeding)
    {
        try { return manager?.InvokeMedkitStart(token, connection, incarnation, serial, bleeding) ?? -1; }
        catch (Exception) { return -2; } // Do not let a policy exception cross the ABI.
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int SetNegotiatedServiceDispatchV1(uint version, nuint size, IntPtr callback, IntPtr context)
    {
        if (manager is null || version != 1 || size != (nuint)IntPtr.Size ||
            callback == IntPtr.Zero || context == IntPtr.Zero) return 1;
        try { SLForge.SDK.Plugin.NegotiatedService.Configure(callback, context); return 0; }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int SetGameApi(uint version, uint size, IntPtr api)
    {
        try
        {
            if (api == IntPtr.Zero || version != 1 ||
                size != (uint)sizeof(SLForge.SDK.Native.GameApiNative)) return 1;
            SLForge.SDK.Native.SlForgeGame.SetApi(*(SLForge.SDK.Native.GameApiNative*)api);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    /// Separately versioned, optional player extension. The base ABI-2 table is unchanged.
    /// Append-only growth is accepted: a newer host table with extra trailing
    /// functions copies only the known prefix; a smaller table is rejected.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int SetPlayerApiV1(uint version, uint size, IntPtr api)
    {
        try
        {
            if (manager is null || api == IntPtr.Zero || version != 1 ||
                size < (uint)sizeof(SLForge.SDK.Native.PlayerApiNative) ||
                size % (uint)IntPtr.Size != 0) return 1;
            SLForge.SDK.Native.SlForgeGame.SetPlayerApi(*(SLForge.SDK.Native.PlayerApiNative*)api);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int SetGameplayApiV1(uint version, uint size, IntPtr api)
    {
        try
        {
            if (manager is null || api == IntPtr.Zero || version != 1 ||
                size < (uint)sizeof(SLForge.SDK.Native.GameplayApiNative) ||
                size % (uint)IntPtr.Size != 0) return 1;
            SLForge.SDK.Native.SlForgeGame.SetGameplayApi(*(SLForge.SDK.Native.GameplayApiNative*)api);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int SetWorldApiV1(uint version, uint size, IntPtr api)
    {
        try
        {
            if (manager is null || api == IntPtr.Zero || version != 1 ||
                size < (uint)sizeof(SLForge.SDK.Native.WorldApiNative) ||
                size % (uint)IntPtr.Size != 0) return 1;
            SLForge.SDK.Native.SlForgeGame.SetWorldApi(*(SLForge.SDK.Native.WorldApiNative*)api);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    /// <summary>Separate optional Ready-player view read; existing ABI tables are unchanged.</summary>
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int SetPlayerViewApiV1(uint version, uint size, IntPtr api)
    {
        if (manager is null || api == IntPtr.Zero || version != 1 ||
            size != (uint)sizeof(SLForge.SDK.Native.PlayerViewApiNative)) return 1;
        try
        {
            SLForge.SDK.Native.SlForgeGame.SetPlayerViewApi(*(SLForge.SDK.Native.PlayerViewApiNative*)api);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    /// <summary>Separate optional leaf: no change to the ABI22 or WorldApiV1 table.</summary>
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int SetPrivatePointLightApiV1(uint version, uint size, IntPtr api)
    {
        if (manager is null || api == IntPtr.Zero || version != 1 ||
            size != (uint)sizeof(SLForge.SDK.Native.PrivatePointLightApiNative)) return 1;
        try
        {
            SLForge.SDK.Native.SlForgeGame.SetPrivatePointLightApi(*(SLForge.SDK.Native.PrivatePointLightApiNative*)api);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static unsafe int HostAbiContract(byte* buffer, int capacity, int* written)
    {
        try
        {
            if (written == null || buffer == null || capacity <= 0) return 1;
            var contract = SLForge.SDK.Native.SlForgeGame.RuntimeContract();
            *written = System.Text.Encoding.UTF8.GetBytes(contract, new Span<byte>(buffer, capacity));
            return 0;
        }
        catch (Exception) { return 2; }
    }

    /// <summary>Diagnostic contract fingerprint of the loaded SDK (generated with the
    /// game tables). The host compares it with its own generated value and only
    /// warns on mismatch; hard compatibility gates remain version+size.</summary>
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static unsafe int HostAbiFingerprint(byte* buffer, int capacity, int* written)
    {
        try
        {
            if (written == null || capacity < 0 || (capacity > 0 && buffer == null)) return 1;
            var bytes = System.Text.Encoding.UTF8.GetBytes(SLForge.SDK.Native.SlForgeGame.AbiFingerprint);
            *written = bytes.Length;
            if (capacity < bytes.Length) return 3;
            bytes.CopyTo(new Span<byte>(buffer, capacity));
            return 0;
        }
        catch (Exception) { return 2; }
    }

    /// Optional additive export: the managed host reports an event-interest bitmask
    /// (bit 1 = damage) so the Rust side can skip CLR crossings nobody listens to.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static unsafe int SetEventInterestSink(IntPtr context, delegate* unmanaged[Cdecl]<IntPtr, ulong, void> sink)
    {
        try
        {
            var host = manager ?? throw new InvalidOperationException("Host is not started");
            if (context == IntPtr.Zero || sink == null) host.ClearInterestSink();
            else host.SetInterestSink(context, sink);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    /// Optional additive export: the 512-bit form of the interest mask (eight u64
    /// words; word 0 bits 0/1 mirror the ABI 22 mask).
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static unsafe int SetEventInterestSink512(IntPtr context, delegate* unmanaged[Cdecl]<IntPtr, ulong*, uint, void> sink)
    {
        try
        {
            var host = manager ?? throw new InvalidOperationException("Host is not started");
            if (context == IntPtr.Zero || sink == null) host.ClearInterestSink512();
            else host.SetInterestSink512(context, sink);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    /// Optional additive export for per-plugin cost attribution. ABI version stays 2.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static unsafe int SetCallCostSink(IntPtr context, delegate* unmanaged[Cdecl]<IntPtr, byte*, int, byte*, int, ulong, void> sink)
    {
        try
        {
            var host = manager ?? throw new InvalidOperationException("Host is not started");
            if (context == IntPtr.Zero || sink == null) host.ClearCostSink();
            else host.SetCostSink(context, sink);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostHasPendingWork()
    {
        try { return manager?.HasPendingWork()==true ? 1 : 0; }
        catch { return 0; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostCommand(int command, byte* text, int length)
    {
        try
        {
            var host = manager ?? throw new InvalidOperationException("Host is not started");
            var arg = Text(text, length);
            if (command == 1) host.Load(arg);
            else if (command == 2) host.Unload(arg);
            else if (command == 3) host.Reload(arg);
            else if (command == 5) host.LoadScopes(arg);
            else if (command == 6) host.DrainOwnerWork();
            else return 1;
            return 0;
        }
        catch (Exception error) { try { Console.Error.WriteLine($"SLForge lifecycle: {error}"); } catch { } return 2; }
    }

    /// Text-returning lifecycle query: 4=list, 7=info(arg=id), 8=status.
    /// Returns 0 ok, 1 invalid argument, 2 exception, 3 not found.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static unsafe int HostCommandText(int command, byte* text, int length, byte* output, int capacity, int* written)
    {
        try
        {
            var host = manager ?? throw new InvalidOperationException("Host is not started");
            if (output == null || capacity <= 0 || written == null) return 1;
            *written = 0;
            _ = Text(text, length);
            string result;
            switch (command)
            {
                case 4:
                    result = host.ListText();
                    break;
                case 7:
                    result = host.InfoText(Text(text, length)) ?? "";
                    if (result.Length == 0) return 3;
                    break;
                case 8:
                    result = host.StatusText();
                    break;
                default:
                    return 1;
            }
            var bytes = StrictUtf8.GetBytes(result);
            int count = Math.Min(bytes.Length, capacity);
            new ReadOnlySpan<byte>(bytes, 0, count).CopyTo(new Span<byte>(output, capacity));
            *written = bytes.Length;
            return 0;
        }
        catch (Exception error) { try { Console.Error.WriteLine($"SLForge lifecycle: {error}"); } catch { } return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostPlayer(int kind, int connection, uint netId, int playerId, ulong incarnation)
    {
        try { (manager ?? throw new InvalidOperationException("Host is not started")).Player(kind, connection, netId, playerId, incarnation); return 0; }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostRoleChanged(NativeRoleChanged* value)
    {
        try
        {
            if (value == null || value->ConnectionId < 0 || value->PreviousRole is < -128 or > 127 || value->NewRole is < -128 or > 127 || value->Flags > 255 ||
                value->ReasonLen < 0 || value->ReasonLen > 4096 || (value->ReasonLen > 0 && value->ReasonPtr == null)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).RoleChanged(
                new SLForge.SDK.Events.RoleChangedEvent(value->ConnectionId, value->NetId, value->PlayerId, (SLForge.SDK.Features.Roles.RoleTypeId)value->PreviousRole,
                    (SLForge.SDK.Features.Roles.RoleTypeId)value->NewRole, SLForge.SDK.Features.Roles.RoleSpawnFlagsWire.FromWireByte((byte)value->Flags), value->Incarnation, value->Reason));
            return 0;
        }
        catch (Exception) { return 2; }
    }

    /// <summary>Optional plugin-command export. Args cross NUL-joined; the response is
    /// copied once into the caller buffer (truncated, length still reported).</summary>
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostPluginCommand(NativePluginCommand* value)
    {
        try
        {
            if (value == null || value->Handled == null || value->ResponseLen == null ||
                value->NameLen < 0 || value->NameLen > 128 || value->ArgsLen < 0 || value->ArgsLen > 65536 ||
                value->SenderKind is < 0 or > 3 || value->Mode is < 0 or > 2 || (value->NameLen > 0 && value->NamePtr == null) ||
                (value->ArgsLen > 0 && value->ArgsPtr == null) || value->ResponseCap < 0 ||
                (value->ResponseCap > 0 && value->ResponsePtr == null))
                return 1;
            *value->Handled = 0;
            *value->ResponseLen = 0;
            var name = value->NameLen == 0 ? string.Empty
                : StrictUtf8.GetString(new ReadOnlySpan<byte>(value->NamePtr, value->NameLen));
            string[] args = value->ArgsLen == 0 ? [] :
                StrictUtf8.GetString(new ReadOnlySpan<byte>(value->ArgsPtr, value->ArgsLen)).Split('\0');
            bool handled = (manager ?? throw new InvalidOperationException("Host is not started"))
                .PluginCommand(name, args, value->SenderKind, value->ConnectionId, value->Incarnation, value->Permissions, value->Mode, out var response);
            *value->Handled = handled ? 1 : 0;
            if (response is not null && value->ResponseCap > 0)
            {
                var bytes = StrictUtf8.GetBytes(response);
                *value->ResponseLen = bytes.Length;
                bytes.AsSpan(0, Math.Min(bytes.Length, value->ResponseCap))
                    .CopyTo(new Span<byte>(value->ResponsePtr, value->ResponseCap));
            }
            else if (response is not null)
            {
                *value->ResponseLen = StrictUtf8.GetByteCount(response);
            }
            return 0;
        }
        catch (Exception) { return 2; }
    }

    /// <summary>Optional before-role-change export. The struct is a staged copy:
    /// NewRole/Flags/Cancelled written back only after every plugin ran.</summary>
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostBeforeRoleChange(NativeBeforeRoleChange* value)
    {
        try
        {
            if (value == null || value->ConnectionId < 0 || value->PreviousRole is < -128 or > 127 || value->NewRole is < -128 or > 127 ||
                value->Flags > 255 || value->Cancelled is < 0 or > 1 ||
                value->ReasonLen < 0 || value->ReasonLen > 4096 ||
                (value->ReasonLen > 0 && value->ReasonPtr == null))
                return 1;
            var staged = *value;
            (manager ?? throw new InvalidOperationException("Host is not started")).BeforeRoleChange(ref staged);
            *value = staged;
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostPlayerDied(NativePlayerDied* value)
    {
        try
        {
            if (value == null || value->HasAttacker is < 0 or > 1 || value->ConnectionId < 0 ||
                (value->HasAttacker == 1 && value->Attacker < 0) || !double.IsFinite(value->Damage)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).PlayerDied(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostPlayerHealed(NativePlayerHealed* value)
    {
        try
        {
            if (value == null || value->ConnectionId < 0 ||
                !float.IsFinite(value->Amount) || value->Amount < 0 ||
                !float.IsFinite(value->HealthAfter) || value->HealthAfter < 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).PlayerHealed(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostEffectStateChanged(NativeEffectStateChanged* value)
    {
        try
        {
            if (value == null || value->NameLen < 0 || value->NameLen > 4096 ||
                (value->NameLen > 0 && value->NamePtr == null) || value->Enabled is < 0 or > 1 ||
                value->Intensity is < 0 or > 255)
                return 1;
            var name = value->NameLen == 0 ? string.Empty
                : StrictUtf8.GetString(new ReadOnlySpan<byte>(value->NamePtr, value->NameLen));
            (manager ?? throw new InvalidOperationException("Host is not started"))
                .EffectStateChanged(*value, name);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    static bool ValidItemEvent(NativeItemEvent* value) =>
        value != null && value->ConnectionId >= 0 && value->Serial <= ushort.MaxValue
        && value->PreviousSerial <= ushort.MaxValue && value->FromLocker is 0 or 1
        && value->Source is >= 0 and <= 3 && value->Reason is >= 0 and <= 9
        && value->Cause is >= 0 and <= 4;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostItemPickedUp(NativeItemEvent* value)
    {
        try
        {
            if (!ValidItemEvent(value)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).ItemPickedUp(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostItemDropped(NativeItemEvent* value)
    {
        try
        {
            if (!ValidItemEvent(value)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).ItemDropped(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostItemSelected(NativeItemEvent* value)
    {
        try
        {
            if (!ValidItemEvent(value)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).ItemSelected(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostItemRemoved(NativeItemEvent* value)
    {
        try
        {
            if (!ValidItemEvent(value)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).ItemRemoved(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    static bool ValidItemUse(NativeItemUse* value) =>
        value != null && value->ConnectionId >= 0 && value->Serial <= ushort.MaxValue;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostItemUseStarted(NativeItemUse* value)
    {
        try
        {
            if (!ValidItemUse(value)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).ItemUseStarted(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostItemUseActivated(NativeItemUse* value)
    {
        try
        {
            if (!ValidItemUse(value)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).ItemUseActivated(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostItemUseCompleted(NativeItemUse* value)
    {
        try
        {
            if (!ValidItemUse(value)) return 1;
            var host = manager ?? throw new InvalidOperationException("Host is not started");
            var item = value->Custom;
            if (item == null)
            {
                host.ItemUseCompleted(*value);
                return 0;
            }
            if (item->Generation == 0 || item->TypeGeneration == 0 || item->TypePtr == null ||
                item->TypeLen is < 1 or > 128 || item->StateLen is < 0 or > 16384 ||
                (item->StateLen > 0 && item->StatePtr == null)) return 1;
            var id = StrictUtf8.GetString(new ReadOnlySpan<byte>(item->TypePtr, item->TypeLen));
            var state = StrictUtf8.GetString(new ReadOnlySpan<byte>(item->StatePtr, item->StateLen));
            host.ItemUseCompleted(*value, id, state, item->Generation, item->TypeGeneration);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostItemUseCancelled(NativeItemUse* value)
    {
        try
        {
            if (!ValidItemUse(value)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).ItemUseCancelled(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostShotFired(NativeShotFired* value)
    {
        try
        {
            if (value == null || value->ConnectionId < 0 || value->Serial > ushort.MaxValue
                || value->Bullets is < 0 or > 64) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).ShotFired(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostAttachmentChanged(NativeAttachmentChanged* value)
    {
        try
        {
            if (value == null || value->ConnectionId < 0 || value->Serial > ushort.MaxValue) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).AttachmentChanged(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    static bool ValidReload(NativeReloadEvent* value) =>
        value != null && value->ConnectionId >= 0 && value->Serial <= ushort.MaxValue
        && value->Unloading is 0 or 1;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostReloadStarted(NativeReloadEvent* value)
    {
        try
        {
            if (!ValidReload(value)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).ReloadStarted(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostReloadCompleted(NativeReloadEvent* value)
    {
        try
        {
            if (!ValidReload(value)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).ReloadCompleted(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostReloadCancelled(NativeReloadEvent* value)
    {
        try
        {
            if (!ValidReload(value)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).ReloadCancelled(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    static bool ValidWorld(NativeWorldEvent* value) =>
        value != null && value->ConnectionId >= 0 && value->Opened is 0 or 1;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostDoorInteracted(NativeWorldEvent* value)
    {
        try
        {
            if (!ValidWorld(value)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).DoorInteracted(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostElevatorUsed(NativeWorldEvent* value)
    {
        try
        {
            if (!ValidWorld(value)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).ElevatorUsed(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostLockerToggled(NativeWorldEvent* value)
    {
        try
        {
            if (!ValidWorld(value)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).LockerToggled(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostRoundStarted(NativeRoundEvent* value)
    {
        try
        {
            if (value == null || value->PlayersSpawned < 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).RoundStarted(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostRoundEnded(NativeRoundEvent* value)
    {
        try
        {
            if (value == null || value->Winner is < 0 or > 4) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).RoundEnded(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostWaveSpawned(NativeRoundEvent* value)
    {
        try
        {
            if (value == null || value->Wave is < 0 or > 3 || value->Spawned < 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).WaveSpawned(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostWarheadStarted(NativeRoundEvent* value)
    {
        try
        {
            if (value == null || value->Automatic is < 0 or > 1) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).WarheadStarted(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostWarheadDetonated(NativeRoundEvent* value)
    {
        try
        {
            if (value == null) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).WarheadDetonated(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostAbilityUsed(NativeAbilityUsed* value)
    {
        try
        {
            if (value == null || value->ConnectionId < 0 || value->Role is < -128 or > 127
                || value->AbilityIndex < 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).AbilityUsed(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostGeneratorStarted(NativeWorldEvent* value)
    {
        try
        {
            // ColliderId 1 is the generator SWITCH (the only start trigger).
            if (!ValidWorld(value) || value->ColliderId != 1 || value->Chamber != 0 || value->Opened != 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).GeneratorStarted(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostGeneratorEngaged(NativeWorldEvent* value)
    {
        try
        {
            // ConnectionId -1 encodes "no recorded activator" for this event only;
            // the rest of the identity cluster must then be zeroed.
            if (value == null || value->ConnectionId < -1 || value->ColliderId != -1 || value->Chamber != 0
                || value->Opened != 0
                || (value->ConnectionId == -1 && (value->NetId != 0 || value->PlayerId != 0 || value->Incarnation != 0))) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).GeneratorEngaged(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostTeslaShocked(NativeWorldEvent* value)
    {
        try
        {
            if (!ValidWorld(value) || value->ColliderId != -1 || value->Chamber != 0 || value->Opened != 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).TeslaShocked(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostDecontaminationPhaseChanged(NativeDecontaminationPhase* value)
    {
        try
        {
            if (value == null || value->PhaseIndex < 0 || !float.IsFinite(value->Elapsed) || value->Elapsed < 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).DecontaminationPhaseChanged(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostPlayerEscaped(NativePlayerEscaped* value)
    {
        try
        {
            if (value == null || value->ConnectionId < 0 || value->Scenario is < 1 or > 4
                || value->NewRole is < -128 or > 127) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).PlayerEscaped(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostPlayerTeleported(NativePlayerTeleported* value)
    {
        try
        {
            if (value == null || value->ConnectionId < 0
                || !float.IsFinite(value->FromX) || !float.IsFinite(value->FromY) || !float.IsFinite(value->FromZ)
                || !float.IsFinite(value->ToX) || !float.IsFinite(value->ToY) || !float.IsFinite(value->ToZ)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).PlayerTeleported(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostAdminToyInteracted(NativeWorldEvent* value)
    {
        try
        {
            // Chamber encodes Destroyed, Opened encodes Permitted for this event.
            if (!ValidWorld(value) || value->Chamber > 1) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).AdminToyInteracted(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostAudioLogPlaybackStartedV1(NativeWorldEvent* value)
    {
        try
        {
            if (value == null || value->TargetNetId == 0 || value->ConnectionId != -1
                || value->NetId != 0 || value->PlayerId != 0 || value->Incarnation != 0
                || value->ColliderId != -1 || value->Chamber != 0 || value->Opened != 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started"))
                .AudioLogPlaybackStarted(value->TargetNetId);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostLandlineUsed(NativeWorldEvent* value)
    {
        try
        {
            // Chamber encodes the phone state after the interaction for this event.
            if (!ValidWorld(value) || value->ColliderId != -1 || value->Chamber > 5 || value->Opened != 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).LandlineUsed(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    static bool ValidPocket(NativePocketDimension* value) =>
        value != null && value->ConnectionId >= 0 && value->AttackerConnectionId >= -1
        && (value->AttackerConnectionId != -1 || (value->AttackerNetId == 0 && value->AttackerPlayerId == 0 && value->AttackerIncarnation == 0));

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostPocketDimensionCaptured(NativePocketDimension* value)
    {
        try
        {
            if (!ValidPocket(value)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).PocketDimensionCaptured(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostPocketDimensionEscaped(NativePocketDimension* value)
    {
        try
        {
            if (!ValidPocket(value) || value->AttackerConnectionId != -1) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).PocketDimensionEscaped(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostPocketDimensionFailed(NativePocketDimension* value)
    {
        try
        {
            if (!ValidPocket(value) || value->AttackerConnectionId != -1) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).PocketDimensionFailed(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostIntercomUsageStarted(NativeWorldEvent* value)
    {
        try
        {
            if (!ValidWorld(value) || value->TargetNetId != 0 || value->ColliderId != -1 || value->Chamber != 0 || value->Opened != 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).IntercomUsageStarted(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostIntercomUsageEnded(NativeRoundEvent* value)
    {
        try
        {
            if (value == null || value->PlayersSpawned != 0 || value->Winner != 0 || value->Wave != 0
                || value->Spawned != 0 || value->Automatic != 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).IntercomUsageEnded(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostScp914Activated(NativeWorldEvent* value)
    {
        try
        {
            // Chamber encodes the knob setting (0..4) for this event.
            if (!ValidWorld(value) || value->TargetNetId != 0 || value->ColliderId != -1 || value->Chamber > 4 || value->Opened != 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).Scp914Activated(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostThrowableThrown(NativeThrowableThrown* value)
    {
        try
        {
            if (value == null || value->ConnectionId < 0 || value->Serial > ushort.MaxValue
                || !Enum.IsDefined(typeof(SLForge.SDK.Features.Items.ItemTypeId), value->ItemType)
                || value->Full is < 0 or > 1 || value->Cooked is < 0 or > 1) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).ThrowableThrown(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostWarheadCancelled(NativeWorldEvent* value)
    {
        try
        {
            // ConnectionId -1 encodes "no panel actor" for this event only;
            // the rest of the identity cluster must then be zeroed.
            if (value == null || value->ConnectionId < -1 || value->TargetNetId != 0 || value->ColliderId != -1
                || value->Chamber != 0 || value->Opened != 0
                || (value->ConnectionId == -1 && (value->NetId != 0 || value->PlayerId != 0 || value->Incarnation != 0))) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).WarheadCancelled(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostPlayerHandcuffed(NativePocketDimension* value)
    {
        try
        {
            if (!ValidPocket(value)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).PlayerHandcuffed(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostPlayerHandcuffsRemoved(NativePocketDimension* value)
    {
        try
        {
            // AttackerPlayerId carries the removal cause for this event (attacker -1).
            if (value == null || value->ConnectionId < 0 || value->AttackerConnectionId != -1
                || value->AttackerNetId != 0 || value->AttackerIncarnation != 0
                || value->AttackerPlayerId is < 0 or > 4) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).PlayerHandcuffsRemoved(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostCassieAnnouncementQueued(NativeCassieQueued* value)
    {
        try
        {
            if (value == null || value->ContentLen < 0 || value->ContentLen > 65536
                || (value->ContentLen > 0 && value->ContentPtr == null)
                || value->Background is < 0 or > 1 || value->SubtitlesMode is < 0 or > 3
                || !float.IsFinite(value->Priority)) return 1;
            var content = value->ContentLen == 0 ? string.Empty
                : StrictUtf8.GetString(new ReadOnlySpan<byte>(value->ContentPtr, value->ContentLen));
            (manager ?? throw new InvalidOperationException("Host is not started"))
                .CassieAnnouncementQueued(*value, content);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostSpectatingTargetChanged(NativeSpectatingTargetChanged* value)
    {
        try
        {
            if (value == null || value->ConnectionId < 0 || value->NewTargetConnectionId < -1
                || value->PreviousTargetConnectionId < -1
                || (value->NewTargetConnectionId == -1 && (value->NewTargetPlayerId != 0 || value->NewTargetIncarnation != 0))
                || (value->PreviousTargetConnectionId == -1 && (value->PreviousTargetPlayerId != 0 || value->PreviousTargetIncarnation != 0))) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).SpectatingTargetChanged(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostRadioToggled(NativeWorldEvent* value)
    {
        try
        {
            // TargetNetId carries the radio serial for this event; Chamber the range index.
            if (!ValidWorld(value) || value->ColliderId != -1 || value->Chamber > 255 || value->TargetNetId > ushort.MaxValue) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).RadioToggled(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostWarheadLeverToggled(NativeWorldEvent* value)
    {
        try
        {
            if (!ValidWorld(value) || value->ColliderId != -1 || value->Chamber != 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).WarheadLeverToggled(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostGeneratorUnlocked(NativeWorldEvent* value)
    {
        try
        {
            if (!ValidWorld(value) || value->ColliderId != 0 || value->Chamber != 0 || value->Opened != 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).GeneratorUnlocked(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostGeneratorDoorToggled(NativeWorldEvent* value)
    {
        try
        {
            if (!ValidWorld(value) || value->ColliderId != 0 || value->Chamber != 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).GeneratorDoorToggled(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostGeneratorActivationStopped(NativeWorldEvent* value)
    {
        try
        {
            // ColliderId 1 = switch toggle-off, 2 = cancel button; Opened mirrors the latter.
            if (!ValidWorld(value) || value->ColliderId is < 1 or > 2 || value->Chamber != 0
                || (value->Opened != 0) != (value->ColliderId == 2)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).GeneratorActivationStopped(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostVoiceChannelChanged(NativeWorldEvent* value)
    {
        try
        {
            // Chamber encodes the voice channel for this event.
            if (!ValidWorld(value) || value->TargetNetId != 0 || value->ColliderId != -1 || value->Chamber is < 1 or > 10 || value->Opened != 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).VoiceChannelChanged(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostMuteFlagsChanged(NativeWorldEvent* value)
    {
        try
        {
            if (!ValidWorld(value) || value->TargetNetId != 0 || value->ColliderId != -1 || value->Chamber > 15 || value->Opened != 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).MuteFlagsChanged(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostRoundRestartRequested(NativeRoundEvent* value)
    {
        try
        {
            if (value == null || value->PlayersSpawned != 0 || value->Winner != 0 || value->Wave != 0
                || value->Spawned != 0 || value->Automatic is < 0 or > 1) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).RoundRestartRequested(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostRoundRestarted(NativeRoundEvent* value)
    {
        try
        {
            if (value == null || value->PlayersSpawned != 0 || value->Winner != 0 || value->Wave != 0
                || value->Spawned != 0 || value->Automatic != 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).RoundRestarted(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostScp914KnobChanged(NativeWorldEvent* value)
    {
        try
        {
            // ColliderId encodes the previous setting, Chamber the current one.
            if (!ValidWorld(value) || value->TargetNetId != 0 || value->ColliderId is < 0 or > 4 || value->Chamber > 4 || value->Opened != 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).Scp914KnobChanged(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostGrenadeExploded(NativeGrenadeExploded* value)
    {
        try
        {
            if (value == null || value->AttackerConnectionId < -1
                || !float.IsFinite(value->PositionX) || !float.IsFinite(value->PositionY) || !float.IsFinite(value->PositionZ)
                || (value->AttackerConnectionId == -1 && (value->AttackerNetId != 0 || value->AttackerPlayerId != 0 || value->AttackerIncarnation != 0))) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).GrenadeExploded(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostJailbirdAttacked(NativeJailbirdAttacked* value)
    {
        try
        {
            if (value == null || value->ConnectionId < 0 || value->Serial > ushort.MaxValue
                || value->Charged is < 0 or > 1 || value->HitPlayer is < 0 or > 1
                || !float.IsFinite(value->Damage) || value->Damage < 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).JailbirdAttacked(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostJailbirdExploded(NativeItemUse* value)
    {
        try
        {
            if (value == null || value->ConnectionId < 0 || value->Serial > ushort.MaxValue
                || value->ItemType != (int)SLForge.SDK.Features.Items.ItemTypeId.Jailbird) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).JailbirdExploded(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostScp914CycleCompleted(NativeWorldEvent* value)
    {
        try
        {
            // ConnectionId -1 encodes "no activator" for this event only; ColliderId carries the mode.
            if (value == null || value->ConnectionId < -1 || value->TargetNetId != 0
                || value->ColliderId is < 0 or > 7 || value->Chamber > 4 || value->Opened != 0
                || (value->ConnectionId == -1 && (value->NetId != 0 || value->PlayerId != 0 || value->Incarnation != 0))) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).Scp914CycleCompleted(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostWarheadPanelUnlocked(NativeWorldEvent* value)
    {
        try
        {
            if (!ValidWorld(value) || value->ColliderId != -1 || value->Chamber != 0 || value->Opened != 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).WarheadPanelUnlocked(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostVoiceStartedTransmitting(NativeWorldEvent* value)
    {
        try
        {
            if (!ValidWorld(value) || value->TargetNetId != 0 || value->ColliderId != -1 || value->Chamber != 0 || value->Opened != 0) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).VoiceStartedTransmitting(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostDryFired(NativeItemUse* value)
    {
        try
        {
            if (value == null || value->ConnectionId < 0 || value->Serial > ushort.MaxValue) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).DryFired(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostMicroHidExploded(NativeItemUse* value)
    {
        try
        {
            if (value == null || value->ConnectionId < 0 || value->Serial > ushort.MaxValue
                || value->ItemType != (int)SLForge.SDK.Features.Items.ItemTypeId.MicroHid) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).MicroHidExploded(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostMicroHidWindDown(NativeJailbirdAttacked* value)
    {
        try
        {
            // Readiness rides in the Damage slot; Charged/HitPlayer are pinned 0/1 for this event.
            if (value == null || value->ConnectionId < 0 || value->Serial > ushort.MaxValue
                || value->Charged != 0 || value->HitPlayer != 1
                || !float.IsFinite(value->Damage) || value->Damage < 0 || value->Damage > 1) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started")).MicroHidWindDown(*value);
            return 0;
        }
        catch (Exception) { return 2; }
    }

    static bool ValidCustomEffect(NativeCustomEffect* value, bool removed)
    {
        if (value == null || value->ConnectionId < 0 || value->Generation == 0
            || value->TypeLen is < 1 or > 128 || value->TypePtr == null
            || !float.IsFinite(value->Intensity) || !float.IsFinite(value->Remaining)
            || value->Remaining < 0) return false;
        if (removed && value->Cause is < 0 or > 5) return false;
        if (!removed && value->Cause != 0) return false;
        return true;
    }

    static string DecodeCustomEffectType(byte* ptr, int len) =>
        StrictUtf8.GetString(new ReadOnlySpan<byte>(ptr, len));

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostBeforeCustomEffectApplied(NativeCustomEffectBefore* value)
    {
        try
        {
            if (value == null || value->ConnectionId < 0
                || value->TypeLen is < 1 or > 128 || value->TypePtr == null
                || value->Cancelled is < 0 or > 1
                || !float.IsFinite(value->Intensity) || !float.IsFinite(value->Duration)
                || !float.IsFinite(value->HealPerSec)) return 1;
            var typeId = DecodeCustomEffectType(value->TypePtr, value->TypeLen);
            var staged = *value;
            (manager ?? throw new InvalidOperationException("Host is not started"))
                .BeforeCustomEffectApplied(ref staged, typeId);
            if (staged.Cancelled is < 0 or > 1 || !float.IsFinite(staged.Intensity)
                || !float.IsFinite(staged.Duration) || !float.IsFinite(staged.HealPerSec)) return 1;
            *value = staged;
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostCustomEffectApplied(NativeCustomEffect* value)
    {
        try
        {
            if (!ValidCustomEffect(value, removed: false)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started"))
                .CustomEffectApplied(*value, DecodeCustomEffectType(value->TypePtr, value->TypeLen));
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostCustomEffectRemoved(NativeCustomEffect* value)
    {
        try
        {
            if (!ValidCustomEffect(value, removed: true)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started"))
                .CustomEffectRemoved(*value, DecodeCustomEffectType(value->TypePtr, value->TypeLen));
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostCustomEffectTicked(NativeCustomEffect* value)
    {
        try
        {
            if (!ValidCustomEffect(value, removed: false)) return 1;
            (manager ?? throw new InvalidOperationException("Host is not started"))
                .CustomEffectTicked(*value, DecodeCustomEffectType(value->TypePtr, value->TypeLen));
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostConnection(int kind, int connectionId)
    {
        try { (manager ?? throw new InvalidOperationException("Host is not started")).Connection(kind, connectionId); return 0; }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostConnectionOpening(NativeConnectionOpening* value)
    {
        try
        {
            if (value == null || value->Cancelled is < 0 or > 1) return 1;
            var result = *value;
            (manager ?? throw new InvalidOperationException("Host is not started")).ConnectionOpening(ref result);
            *value = result;
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int HostDamage(NativeDamage* damage)
    {
        try
        {
            if (damage == null || damage->HasAttacker is < 0 or > 1 || damage->Cancelled is < 0 or > 1 ||
                damage->Victim < 0 || (damage->HasAttacker == 1 && damage->Attacker < 0) ||
                damage->VictimRole is < -128 or > 127 ||
                damage->VictimIsScp is < 0 or > 1 || damage->VictimGodMode is < 0 or > 1 ||
                !double.IsFinite(damage->Damage)) return 1;
            var result = *damage;
            (manager ?? throw new InvalidOperationException("Host is not started")).Damage(ref result);
            *damage = result;
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int ManagedServiceCall(ManagedServiceCallArgs* args)
    {
        // Catch failures in the error handler too. Native callers still owe
        // valid pointers and spans for the duration of this synchronous call.
        try { return ManagedServiceCallCore(args); }
        catch (Exception) { return 2; }
    }

    static int ManagedServiceCallCore(ManagedServiceCallArgs* args)
    {
        try
        {
            if (args == null || args->OutWritten == null) return 2;
            *args->OutWritten = 0;
            var host = manager;
            if (host is null) return WriteAbiError(args->OutPtr, args->OutLen, args->OutWritten, "unavailable", "Host is not started");
            var service = Text(args->ServicePtr, args->ServiceLen);
            var method = Text(args->MethodPtr, args->MethodLen);
            var payload = args->ArgsPtr == null || args->ArgsLen <= 0
                ? ReadOnlySpan<byte>.Empty
                : new ReadOnlySpan<byte>(args->ArgsPtr, args->ArgsLen);
            var result = host.CallAbiService(service, version: args->Version, method, payload);
            return WriteOut(args->OutPtr, args->OutLen, args->OutWritten, result, 0);
        }
        catch (KeyNotFoundException error)
        {
            return args == null || args->OutWritten == null
                ? 2
                : WriteAbiError(args->OutPtr, args->OutLen, args->OutWritten, "not_found", error.Message);
        }
        catch (SLForge.SDK.Plugin.ServiceCallException error)
        {
            return args == null || args->OutWritten == null
                ? 2
                : WriteAbiError(args->OutPtr, args->OutLen, args->OutWritten, error.Code, error.Message);
        }
        catch (Exception error)
        {
            return args == null || args->OutWritten == null
                ? 2
                : WriteAbiError(args->OutPtr, args->OutLen, args->OutWritten, "internal", error.Message);
        }
    }

    // Keep the existing native MANAGED_OUTPUT_MAX frame limit, including two
    // little-endian lengths. Do not truncate or reclassify a valid error.
    const int MaxManagedErrorTextBytes = 1024 * 1024 - 2 * sizeof(uint);

    static int WriteAbiError(byte* outPtr, int outLen, int* outWritten, string? code, string? message)
    {
        if (code is null || message is null || code.Length > MaxManagedErrorTextBytes ||
            message.Length > MaxManagedErrorTextBytes - code.Length)
            return 2;

        var utf8 = System.Text.Encoding.UTF8;
        var codeBytes = utf8.GetByteCount(code);
        if (codeBytes > MaxManagedErrorTextBytes ||
            utf8.GetByteCount(message) > MaxManagedErrorTextBytes - codeBytes)
            return 2;

        var w = new SLForge.SDK.Plugin.AbiWriter();
        w.String(code);
        w.String(message);
        return WriteOut(outPtr, outLen, outWritten, w.ToArray(), 1);
    }

    static int WriteOut(byte* outPtr, int outLen, int* outWritten, byte[] bytes, int status)
    {
        if (bytes.Length > outLen || outPtr == null)
        {
            *outWritten = bytes.Length;
            return 3;
        }
        bytes.AsSpan().CopyTo(new Span<byte>(outPtr, bytes.Length));
        *outWritten = bytes.Length;
        return status;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int StopHost()
    {
        var host = manager;
        if (host is null) return 1;

        var detached = false;
        try
        {
            return ManagedTerminalStop.Run(host.CheckLifecycle,
                () =>
                {
                    host.RetireServiceEventLifetime();
                    stopping = true;
                    manager = null;
                    detached = true;
                },
                // Keep native sinks available while unload callbacks retire
                // their scopes. Every reset is attempted even after a failure.
                ("plugin unload", host.Dispose),
#if SLFORGE_TERMINAL_STOP_CONTRACT
                ("fixture ordinary cleanup", HybridTerminalStopFixture.FailFirst),
#endif
                ("cost sink", host.ClearCostSink),
                ("interest sink", host.ClearInterestSink),
                ("interest mask sink", host.ClearInterestSink512),
                ("legacy service SDK", SLForge.SDK.Plugin.SlForgeNative.Reset),
                ("negotiated service SDK", SLForge.SDK.Plugin.NegotiatedService.Reset),
                ("game SDK", SLForge.SDK.Native.SlForgeGame.Reset));
        }
        catch (Exception) { return 2; }
        finally { if (detached) stopping = false; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int AbiVersion() => 22;

    // This fixture only touches a borrowed event and a separate native counter.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int Damage(DamageProbe* incoming, delegate* unmanaged[Cdecl]<long, long*, int> add)
    {
        try
        {
            if (incoming == null || incoming->Size != sizeof(DamageProbe) || add == null) return 1;
            var value = *incoming;
            if (value.Victim == -1) throw new InvalidOperationException("Fixture exception");
            long ignored = 0;
            if (add(1, &ignored) != 0) return 3;
            value.Damage *= 0.5f;
            if (value.Victim == 42) value.Cancelled = 1;
            *incoming = value;
            return 0;
        }
        catch (Exception) { return 2; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static long Identity(long value) => value;

    [MethodImpl(MethodImplOptions.NoInlining)]
    static long ManagedIdentity(long value) => value;

    // Measures calls inside a single managed invocation; mode 0 is managed-to-managed,
    // mode 1 invokes the supplied native callback on each iteration.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int Benchmark(int mode, int iterations, delegate* unmanaged[Cdecl]<long, long*, int> add, BenchmarkResult* result)
    {
        try
        {
            if (result == null || result->Size != sizeof(BenchmarkResult) || iterations <= 0 || (mode != 0 && mode != 1) || (mode == 1 && add == null)) return 1;
            long value = 0;
            var allocated = GC.GetAllocatedBytesForCurrentThread();
            var start = System.Diagnostics.Stopwatch.GetTimestamp();
            for (var i = 0; i < iterations; i++)
            {
                if (mode == 0) value = ManagedIdentity(i);
                else if (add(0, &value) != 0) return 3;
            }
            result->ElapsedTicks = System.Diagnostics.Stopwatch.GetTimestamp() - start;
            result->AllocatedBytes = GC.GetAllocatedBytesForCurrentThread() - allocated;
            result->Frequency = System.Diagnostics.Stopwatch.Frequency;
            result->Iterations = iterations;
            result->LastValue = value;
            return 0;
        }
        catch (Exception) { return 2; }
    }

    // All data is borrowed only for this synchronous call. Exceptions never cross the ABI.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    public static int Probe(delegate* unmanaged[Cdecl]<long, long*, int> add, long amount, ProbeResult* result)
    {
        try
        {
            if (add == null || result == null || result->Size != sizeof(ProbeResult)) return 1;
            long value = 0;
            var status = add(amount, &value);
            if (status != 0) return status;
            result->ProcessId = Environment.ProcessId;
            result->NativeValue = value;
            return 0;
        }
        catch (Exception)
        {
            return 2;
        }
    }
}
