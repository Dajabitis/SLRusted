using System.Diagnostics.CodeAnalysis;
using System.Numerics;
using SLForge.SDK.Features.Players;

namespace SLForge.SDK.World;

/// <summary>A ragdoll as it was made. <see cref="Position"/> does not follow one that has moved.</summary>
/// <param name="OwnerPlayerId">0 when it is nobody's.</param>
/// <param name="CreationTime">In seconds on the server's clock.</param>
/// <param name="Room">The index of the room, null outside of rooms.</param>
/// <param name="DamageKind">What killed them, numbered as in <see cref="HitReport"/>, with the three after it.</param>
/// <param name="IsConsumed">SCP-049-2 has eaten it.</param>
public sealed record RagdollDetails(uint NetId, RoleTypeId Role, string Nickname, int OwnerPlayerId, ushort Serial, double CreationTime,
    Vector3 Position, Quaternion Rotation, Vector3 Scale, int? Room,
    int DamageKind, byte DamageTranslation, int DamageSubtype, int DamageWeapon, bool IsConsumed);

/// <summary>The bodies of those who died.</summary>
public static class Ragdolls
{
    /// <summary>Their net ids.</summary>
    public static IReadOnlyList<uint> List => SlForgeGame.RagdollIds();

    public static bool TryRead(uint netId, [NotNullWhen(true)] out RagdollDetails? ragdoll) => SlForgeGame.ReadRagdoll(netId, out ragdoll);

    /// <param name="cause">A ragdoll that has been read before and died the same way. It may be gone.</param>
    /// <param name="scale">Null for the usual one of the role.</param>
    public static bool TrySpawn(RoleTypeId role, string nickname, Vector3 position, Quaternion rotation, out uint netId,
        uint cause = 0, Vector3? scale = null, Player? owner = null) =>
        SlForgeGame.SpawnRagdoll(role, nickname, position, rotation, scale ?? Vector3.Zero, cause, owner?.Handle ?? default, out netId);

    public static bool TryDestroy(uint netId) => SlForgeGame.DestroyCorpse(netId);
}

/// <summary>A pickup that leaves the Pocket Dimension.</summary>
/// <param name="IsReturn">It falls now. Otherwise players are warned that it will.</param>
/// <param name="Position">Where it falls from.</param>
public readonly record struct PocketItem(uint PickupNetId, bool IsReturn, Vector3 Position);

/// <summary>
/// The items that fall out of the Pocket Dimension. Whoever takes them here has to do so every frame and to carry
/// out what they take. The server goes on by itself when nobody has for a second.
/// </summary>
public static class PocketItems
{
    public static bool TryTake(out PocketItem item) => SlForgeGame.NextPocketItem(out item);

    /// <summary>Plays the sound at the place where something will fall.</summary>
    public static void Warn(Vector3 position) => SlForgeGame.DoPocketItem(1, 0, position);

    public static bool TryReturn(uint pickupNetId, Vector3 position) => SlForgeGame.DoPocketItem(2, pickupNetId, position);
}

/// <summary>Things of the game that show something to players.</summary>
public static class GameVisuals
{
    /// <summary>A sinkhole. It does nothing to players unless something allows <see cref="DecisionActions.Sinkhole"/>.</summary>
    public static bool TrySpawnSinkhole(Vector3 position, Quaternion rotation, Vector3 scale, out uint netId) =>
        SlForgeGame.SpawnSinkhole(position, rotation, scale, out netId);

    /// <summary>Only for one of <see cref="TrySpawnSinkhole"/>.</summary>
    public static bool TryDestroySinkhole(uint netId) => SlForgeGame.DestroyCorpse(netId);

    /// <summary>A weapon that can show impacts, and the index of its <c>ImpactEffectsModule</c>.</summary>
    public static bool TryGetImpactModule(out ItemTypeId weapon, out byte index) => SlForgeGame.ImpactModule(out weapon, out index);

    /// <summary>Sends an <c>AutosyncMessage</c> of the game for an item to everybody.</summary>
    public static void SendItemMessage(ItemTypeId type, ushort serial, ReadOnlySpan<byte> payload) => SlForgeGame.SendAutosync(type, serial, payload);

    /// <summary>A place as the game's <c>RelativePosition</c> writes it.</summary>
    public static byte[] WriteRelativePosition(Vector3 position) => SlForgeGame.RelativePosition(position);
}
