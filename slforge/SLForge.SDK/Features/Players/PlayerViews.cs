using System.Numerics;
using SLForge.SDK.Exceptions;

namespace SLForge.SDK.Features.Players;

/// <summary>Reads for the game instance and plugin generation that supplied this context.</summary>
public readonly struct PlayerViews
{
    internal delegate bool ReadEffectivePosition(EntityHandle player, out Vector3 position);

    private readonly CancellationToken lifetime;
    private readonly ReadEffectivePosition? read;

    internal PlayerViews(CancellationToken lifetime, ReadEffectivePosition read)
    {
        this.lifetime = lifetime;
        this.read = read;
    }

    /// <summary>Copies the Ready player's effective role position, including their current spectating target.</summary>
    /// <returns>False for an unoffered capability or an unready, missing or stale player; the output is then zero.</returns>
    /// <remarks>A supported read requires the game owner thread and its current native read permit. Do not retain it across unload.</remarks>
    public bool TryGetEffectiveViewPosition(EntityHandle player, out Vector3 position)
    {
        position = default;
        if (read is null)
        {
            return false;
        }
        if (lifetime.IsCancellationRequested)
        {
            throw new GameApiUnavailableException(GameApiUnavailableReason.ContextRejected);
        }
        return read(player, out position);
    }
}
