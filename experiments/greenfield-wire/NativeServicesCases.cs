using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

internal static unsafe class NativeServicesCases
{
    private static int dispatchCount;

    internal static void Run()
    {
        dispatchCount = 0;
        uint* oldHeader = stackalloc uint[2] { 8, Services.ContractMajor };
        Require(NativeServicesBinding.Bind(oldHeader, 8, out Services old) == BindResult.Ok
            && old.Bytes == 8 && old.TryGetEffectiveViewPosition == null, "old provider");

        Services full = new()
        {
            Bytes = (uint)sizeof(Services),
            Major = Services.ContractMajor,
            TryGetEffectiveViewPosition = &ReadPosition
        };
        Require(NativeServicesBinding.Bind(&full, (nuint)sizeof(Services), out Services latest) == BindResult.Ok
            && latest.TryGetEffectiveViewPosition != null, "known provider");

        int capacity = sizeof(Services) + 8;
        byte* future = stackalloc byte[capacity];
        new Span<byte>(future, capacity).Clear();
        Buffer.MemoryCopy(&full, future, (long)capacity, (long)sizeof(Services));
        uint* header = (uint*)future;
        header[0] = (uint)capacity;
        Require(NativeServicesBinding.Bind(future, (nuint)capacity, out Services limited) == BindResult.Ok
            && limited.Bytes == sizeof(Services), "future provider");

        foreach (uint badLength in new uint[] { 7, 15, (uint)capacity + 8 })
        {
            header[0] = badLength;
            Require(NativeServicesBinding.Bind(future, (nuint)capacity, out Services rejected) == BindResult.BadExtent
                && rejected.TryGetEffectiveViewPosition == null, "bad length");
        }
        header[0] = (uint)sizeof(Services);
        header[1] = Services.ContractMajor + 1;
        Require(NativeServicesBinding.Bind(future, (nuint)capacity, out Services wrongMajor) == BindResult.UnsupportedMajor
            && wrongMajor.TryGetEffectiveViewPosition == null, "wrong major");
        Require(dispatchCount == 0, "binding dispatched a native callback");
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int ReadPosition(nint context, EntityHandle handle, Vec3f* result)
    {
        dispatchCount++;
        return 2;
    }

    private static void Require(bool condition, string example)
    {
        if (!condition)
            throw new InvalidOperationException(example);
    }
}
