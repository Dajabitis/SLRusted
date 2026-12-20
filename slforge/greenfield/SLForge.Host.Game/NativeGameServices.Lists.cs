using SLForge.Greenfield.Wire;
using SLForge.SDK.Exceptions;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Plugin;
using SLForge.SDK.Native;
using SLForge.SDK.World;
using SdkHandle = SLForge.SDK.EntityHandle;
using WireHandle = SLForge.Greenfield.Wire.EntityHandle;

namespace SLForge.Host.Game;

internal sealed unsafe partial class NativeGameServices
{
    internal OwnerGameReads ForGenerationReads(CancellationToken lifetime, object generation)
    {
        RequireOwner();
        RequireLive();
        // Copy only available callbacks from the already prefix-validated table. The
        // adapters still consult this live owner and the generation on every read.
        bool roster = services.Bytes >= 32 && services.ListPlayerRoster != null;
        bool map = services.Bytes >= 56 && services.ListRooms != null
            && services.ListDoors != null && services.ListPickups != null;
        var owner = new WeakReference<object>(generation);
        return new OwnerGameReads(roster ? () => ReadForGeneration(owner, () => ReadRoster(lifetime)) : null,
            map ? () => ReadForGeneration(owner, () => CaptureMap(lifetime)) : null,
            services.Bytes >= 64 && services.ResolveCommandSender != null
                ? (connection, incarnation) => ReadForGeneration(owner, () => ResolveSender(lifetime, connection, incarnation))
                : null);
    }

    private T ReadForGeneration<T>(WeakReference<object> owner, Func<T> read)
    {
        RequireOwner();
        RequireLive();
        if (!owner.TryGetTarget(out var generation) || !ReferenceEquals(generation, SlForgeNative.SubscriptionTag))
            throw new GameApiUnavailableException(GameApiUnavailableReason.ContextRejected);
        return read();
    }

    private SLForge.SDK.Features.Players.PlayerIdentity? ResolveSender(
        CancellationToken lifetime, int connection, ulong incarnation)
    {
        if (lifetime.IsCancellationRequested)
            throw new GameApiUnavailableException(GameApiUnavailableReason.ContextRejected);
        EnterRead();
        try
        {
            CommandSenderRow row = default;
            if (!GameInterop.Accepted(services.ResolveCommandSender(gameToken, connection, incarnation, &row)))
                return null;
            if (connection < 0 || incarnation == 0 || row.Incarnation != incarnation ||
                row.Handle.Id != (uint)connection || row.Handle.Generation == 0 || row.NetId == 0)
                throw GameInterop.InvalidResult();
            return new SLForge.SDK.Features.Players.PlayerIdentity(AsHandle(row.Handle), connection, row.NetId, row.PlayerId);
        }
        finally { inRead = false; }
    }

    private IReadOnlyList<PlayerRosterEntry> ReadRoster(CancellationToken lifetime)
    {
        var rows = ReadList<RosterRow>(lifetime,
            (token, output, capacity, count) => services.ListPlayerRoster(token, output, capacity, count));
        var result = new PlayerRosterEntry[rows.Length];
        for (int i = 0; i < rows.Length; i++)
        {
            ref readonly var row = ref rows[i];
            if (row.Handle.Generation == 0 || row.NetId == 0
                || (i != 0 && rows[i - 1].Handle.Id >= row.Handle.Id))
                throw GameInterop.InvalidResult();
            result[i] = new(AsHandle(row.Handle), row.NetId, row.PlayerId);
        }
        return Array.AsReadOnly(result);
    }

    private MapSnapshot CaptureMap(CancellationToken lifetime)
    {
        var rooms = ReadList<RoomRow>(lifetime,
            (token, output, capacity, count) => services.ListRooms(token, output, capacity, count));
        var copiedRooms = new Room[rooms.Length];
        ulong world = rooms.Length == 0 ? 0 : rooms[0].WorldId;
        for (int i = 0; i < rooms.Length; i++)
        {
            ref readonly var r = ref rooms[i];
            if (world == 0 || r.WorldId != world || r.Reserved != 0 || !IsBool(r.HasLight)
                || !IsFinite(r.Position) || (i != 0 && rooms[i - 1].Index >= r.Index))
                throw GameInterop.InvalidResult();
            copiedRooms[i] = new Room(new RoomSnapshot(r.WorldId, r.Index, r.Name, r.Zone,
                new(r.Position.X, r.Position.Y, r.Position.Z), r.HasLight != 0));
        }

        var doors = ReadList<DoorRow>(lifetime,
            (token, output, capacity, count) => services.ListDoors(token, output, capacity, count));
        var copiedDoors = new Door[doors.Length];
        for (int i = 0; i < doors.Length; i++)
        {
            ref readonly var r = ref doors[i];
            if (!IsObject(r.Handle) || r.Room < -1 || !IsBool(r.TargetOpen) || !IsBool(r.CardRequired)
                || !IsBool(r.Damageable) || !IsFinite(r.Position))
                throw GameInterop.InvalidResult();
            copiedDoors[i] = new Door(new DoorSnapshot(AsHandle(r.Handle), r.Component, r.Room < 0 ? null : r.Room,
                r.TargetOpen != 0, r.Locks, r.CardRequired != 0, r.Damageable != 0,
                new(r.Position.X, r.Position.Y, r.Position.Z)));
        }

        var pickups = ReadList<PickupRow>(lifetime,
            (token, output, capacity, count) => services.ListPickups(token, output, capacity, count));
        var copiedPickups = new Pickup[pickups.Length];
        for (int i = 0; i < pickups.Length; i++)
        {
            ref readonly var r = ref pickups[i];
            if (!IsObject(r.Handle) || r.Serial > ushort.MaxValue || r.SavedAmmo is < -1 or > ushort.MaxValue
                || !IsBool(r.Locked) || !IsFinite(r.Position)
                || !float.IsFinite(r.Rotation.X) || !float.IsFinite(r.Rotation.Y)
                || !float.IsFinite(r.Rotation.Z) || !float.IsFinite(r.Rotation.W)
                || (i != 0 && pickups[i - 1].Handle.Id >= r.Handle.Id))
                throw GameInterop.InvalidResult();
            copiedPickups[i] = new Pickup(new PickupSnapshot(AsHandle(r.Handle), (ItemTypeId)r.ItemType,
                (ushort)r.Serial, new(r.Position.X, r.Position.Y, r.Position.Z),
                new(r.Rotation.X, r.Rotation.Y, r.Rotation.Z, r.Rotation.W), r.Locked != 0,
                r.SavedAmmo < 0 ? null : (ushort)r.SavedAmmo));
        }
        return new MapSnapshot(Array.AsReadOnly(copiedRooms), Array.AsReadOnly(copiedDoors),
            Array.AsReadOnly(copiedPickups));
    }

    private static SdkHandle AsHandle(WireHandle value) => new(value.Id, value.Generation);
    private static bool IsObject(WireHandle value) => value.Id != 0 && value.Generation != 0;
    private static bool IsBool(int value) => value is 0 or 1;
    private static bool IsFinite(Vec3f value) =>
        float.IsFinite(value.X) && float.IsFinite(value.Y) && float.IsFinite(value.Z);
}
