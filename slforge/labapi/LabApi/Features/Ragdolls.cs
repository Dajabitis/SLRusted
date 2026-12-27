extern alias sdk;
using System.Diagnostics.CodeAnalysis;
using PlayerRoles;
using PlayerRoles.Ragdolls;
using PlayerStatsSystem;
using UnityEngine;
using SdkRagdolls = sdk::SLForge.SDK.World.Ragdolls;
using SdkRole = sdk::SLForge.SDK.Features.Roles.RoleTypeId;

namespace LabApi.Features.Wrappers;

/// <summary>A body. The same one is always the same object, and stays as it was made.</summary>
public class Ragdoll
{
    private static readonly Dictionary<uint, Ragdoll> Known = [];
    private bool _isDestroyed;
    private bool _isConsumed;

    private Ragdoll(sdk::SLForge.SDK.World.RagdollDetails read)
    {
        StandardDamageHandler handler = StandardDamageHandler.Of(read.DamageKind, read.DamageTranslation, read.DamageSubtype, read.DamageWeapon);
        handler.Ragdoll = read.NetId;
        ReferenceHub? owner = read.OwnerPlayerId == 0 ? null : Player.List.FirstOrDefault(player => player.PlayerId == read.OwnerPlayerId)?.ReferenceHub;
        (Position, Room) = (new(read.Position.X, read.Position.Y, read.Position.Z), read.Room is { } room ? Room.At(room) : null);
        Base = new BasicRagdoll(read.NetId, new((RoleTypeId)read.Role, read.Nickname, handler, Position,
            new(read.Rotation.X, read.Rotation.Y, read.Rotation.Z, read.Rotation.W), new(read.Scale.X, read.Scale.Y, read.Scale.Z),
            read.CreationTime, owner, read.Serial));
        Base.Real = new RagdollPlace(this);
        _isConsumed = read.IsConsumed;
    }

    internal static void ForgetAll()
    {
        Known.Clear();
        MadeByPlugins.Clear();
    }

    /// <summary>Those that are nobody's death.</summary>
    internal static HashSet<uint> MadeByPlugins { get; } = [];

    internal static Ragdoll? Find(uint netId)
    {
        if (Known.TryGetValue(netId, out Ragdoll? known))
            return known;
        if (!ServerTurn.IsOpen || !SdkRagdolls.TryRead(netId, out var read))
            return null;
        return Known[netId] = new Ragdoll(read);
    }

    /// <summary>The numbers of those that are there.</summary>
    internal static HashSet<uint> ReadAll()
    {
        HashSet<uint> now = [.. SdkRagdolls.List];
        foreach (Ragdoll gone in Known.Values.Where(known => !now.Contains(known.Base.netId)).ToArray())
            gone.End();
        MadeByPlugins.IntersectWith(now);
        return now;
    }

    private void End()
    {
        _isDestroyed = true;
        Known.Remove(Base.netId);
    }

    /// <summary>Those known already while the server cannot be asked.</summary>
    public static IReadOnlyCollection<Ragdoll> List =>
        ServerTurn.IsOpen ? [.. ReadAll().Select(Find).OfType<Ragdoll>()] : [.. Known.Values];

    public static Ragdoll? Get(BasicRagdoll? ragdoll) => ragdoll is null ? null : Known.Values.FirstOrDefault(known => ReferenceEquals(known.Base, ragdoll));
    public static bool TryGet(BasicRagdoll? baseRagdoll, [NotNullWhen(true)] out Ragdoll? ragdoll) => (ragdoll = Get(baseRagdoll)) is not null;

    public BasicRagdoll Base { get; }
    internal Room? Room { get; }
    public RoleTypeId Role => Base.Info.RoleType;
    public string Nickname => Base.Info.Nickname;
    public DamageHandlerBase DamageHandler => Base.Info.Handler;
    public Vector3 Position { get; }
    public Quaternion Rotation => Base.Info.StartRelativeRotation;
    public Vector3 Scale => Base.Info.Scale;
    public ushort Serial => Base.Info.Serial;

    /// <summary>Eaten by SCP-049-2.</summary>
    public bool IsConsumed
    {
        get
        {
            if (!IsDestroyed && ServerTurn.IsOpen && SdkRagdolls.TryRead(Base.netId, out var read))
                _isConsumed = read.IsConsumed;
            return _isConsumed;
        }
    }

    public bool IsDestroyed
    {
        get
        {
            if (!_isDestroyed && ServerTurn.IsOpen && !SdkRagdolls.TryRead(Base.netId, out _))
                End();
            return _isDestroyed;
        }
    }

    public static Ragdoll? SpawnRagdoll(Player player, DamageHandlerBase handler) =>
        SpawnRagdoll(player.Role, player.Position, player.Rotation, handler, player.Nickname, null, null, player.ReferenceHub);

    /// <param name="handler">That of another ragdoll, so that it tells the same. Of any other, nobody knows how they died.</param>
    /// <param name="serial">The server gives it one itself.</param>
    /// <returns>Null when there is no ragdoll for the role, and in events that hold an action.</returns>
    public static Ragdoll? SpawnRagdoll(RoleTypeId role, Vector3 position, Quaternion rotation, DamageHandlerBase handler, string nickname,
        Vector3? scale = null, ushort? serial = null, ReferenceHub? owner = null)
    {
        System.Numerics.Vector3? size = scale is { } given ? new(given.x, given.y, given.z) : null;
        if (!ServerTurn.IsOpen || !SdkRagdolls.TrySpawn((SdkRole)role, nickname, new(position.x, position.y, position.z),
            new(rotation.x, rotation.y, rotation.z, rotation.w), out uint netId, handler?.Ragdoll ?? 0, size, Player.Get(owner)?.Sdk))
            return null;
        MadeByPlugins.Add(netId);
        return Find(netId);
    }

    public void Destroy() => ServerTurn.Do(() =>
    {
        if (!_isDestroyed)
            SdkRagdolls.TryDestroy(Base.netId);
        End();
    });

    public override string ToString() => $"[Ragdoll: Role={Role}, Nickname={Nickname}, Position={Position}]";
}

internal sealed class RagdollPlace(Ragdoll ragdoll) : IPlace
{
    public uint Id => ragdoll.Base.netId;
    public string Name => $"{ragdoll.Role} Ragdoll(Clone)";
    public bool Exists => !ragdoll.IsDestroyed;
    public Vector3 Position { get => ragdoll.Position; set => throw Stays(); }
    public Quaternion Rotation { get => ragdoll.Rotation; set => throw Stays(); }
    public Vector3 Scale { get => ragdoll.Scale; set => throw Stays(); }
    public void Destroy() => ragdoll.Destroy();

    private static NotSupportedException Stays() => new("A ragdoll cannot be moved. Destroy it and spawn another one");
}
