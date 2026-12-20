using System.Numerics;
using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.SDK.Exceptions;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Native;
using PlayerHandle = SLForge.SDK.EntityHandle;
using WireHandle = SLForge.Greenfield.Wire.EntityHandle;

namespace SLForge.Host.Game;

internal sealed unsafe partial class NativeGameServices
{
    private readonly int ownerThread = Environment.CurrentManagedThreadId;
    private readonly PlayerViews.ReadEffectivePosition readPosition;
    private Services services;
    private nint gameToken;
    private bool inRead;

    internal NativeGameServices(nint gameToken, void* table, nuint availableBytes)
    {
        if (gameToken == 0)
        {
            throw new ArgumentOutOfRangeException(nameof(gameToken));
        }
        var result = NativeServicesBinding.Bind(table, availableBytes, out services);
        if (result != BindResult.Ok)
        {
            throw new InvalidDataException($"Native game services table rejected: {result}.");
        }
        // Rust owns this non-reused numeric identity; it is not an address and is never dereferenced here.
        this.gameToken = gameToken;
        readPosition = TryReadPosition;
    }

    internal bool HasEventInterestPublisher => services.SetEventInterestWord != null;

    internal delegate* unmanaged[Cdecl]<nint, uint, ulong, int> CaptureEventInterestPublisher()
    {
        RequireOwner();
        RequireLive();
        if (services.SetEventInterestWord == null)
            throw new InvalidOperationException("The native provider does not publish event interest.");
        return services.SetEventInterestWord;
    }

    internal PlayerViews ForGeneration(CancellationToken lifetime)
    {
        RequireOwner();
        RequireLive();
        return services.TryGetEffectiveViewPosition == null ? default : new PlayerViews(lifetime, readPosition);
    }

    internal void Revoke()
    {
        RequireOwner();
        if (inRead)
        {
            throw new InvalidOperationException("The native game services are in use on this owner.");
        }
        services = default;
        gameToken = 0;
    }

    internal delegate int ScopedListCopy<T>(nint context, T* output, int capacity, int* count)
        where T : unmanaged;

    /// <summary>Shared bounded copy for typed optional lists once their capability has bound.</summary>
    internal T[] ReadList<T>(CancellationToken lifetime, ScopedListCopy<T> copy) where T : unmanaged
    {
        ArgumentNullException.ThrowIfNull(copy);
        if (lifetime.IsCancellationRequested)
            throw new GameApiUnavailableException(GameApiUnavailableReason.ContextRejected);
        EnterRead();
        try
        {
            return GameInterop.ReadBuffer<T>((output, capacity, count) => copy(gameToken, output, capacity, count),
                SlForgeGame.MaxPlayerEntries);
        }
        finally
        {
            inRead = false;
        }
    }

    private bool TryReadPosition(PlayerHandle player, out Vector3 position)
    {
        position = default;
        EnterRead();
        try
        {
            var handle = new WireHandle { Id = player.Id, Generation = player.Generation };
            Vec3f value = default;
            int status = services.TryGetEffectiveViewPosition(gameToken, handle, &value);
            if (!GameInterop.Accepted(status))
            {
                return false;
            }
            position = new Vector3(value.X, value.Y, value.Z);
            return true;
        }
        finally
        {
            inRead = false;
        }
    }

    private void EnterRead()
    {
        RequireOwner();
        RequireLive();
        if (inRead)
            throw new GameApiUnavailableException(GameApiUnavailableReason.ContextRejected);
        inRead = true;
    }

    private void RequireOwner()
    {
        if (Environment.CurrentManagedThreadId != ownerThread)
        {
            throw new GameApiUnavailableException(GameApiUnavailableReason.WrongThread);
        }
    }

    private void RequireLive()
    {
        if (gameToken == 0)
        {
            throw new GameApiUnavailableException(GameApiUnavailableReason.ContextRejected);
        }
    }
}
