using System.Numerics;
using SLForge.SDK.Features.Players;

namespace SLForge.SDK.World;

/// <summary>Grenades, SCP-018, SCP-2176 and SCP-244 in the world, by their network id. <see cref="Physics.TryAim"/> finds them.</summary>
public static class Throwables
{
    /// <summary>A frag or flash grenade that is active already.</summary>
    /// <param name="fuse">Seconds. A negative one keeps the grenade's own.</param>
    public static bool TryThrow(ItemTypeId type, Vector3 position, Quaternion rotation, Vector3 velocity, Player owner, out uint netId, float fuse = -1) =>
        SlForgeGame.ThrowGrenade(owner.Handle, type, position, rotation, velocity, fuse, out netId);

    /// <summary>Who is blamed for what it does.</summary>
    public static bool TrySetOwner(uint netId, Player owner) => SlForgeGame.SetThrowableOwner(netId, owner.Handle);
    /// <summary>Adds to its speed.</summary>
    public static bool TryPush(uint netId, Vector3 velocity) => SlForgeGame.PushThrowable(netId, velocity);
    /// <summary>As <see cref="TryPush"/>, with a force in newtons for one physics step.</summary>
    public static bool TryAddForce(uint netId, Vector3 force) => SlForgeGame.ForceThrowable(netId, force);
    /// <summary>It goes off after so many seconds. A dropped SCP-018 starts to bounce.</summary>
    public static bool TrySetFuse(uint netId, float seconds) => SlForgeGame.FuseThrowable(netId, seconds);
    /// <summary>Breaks SCP-2176 or a dropped SCP-244.</summary>
    public static bool TryShatter(uint netId) => SlForgeGame.ShatterThrowable(netId);
}
