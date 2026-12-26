using System.Numerics;
using static SLForge.SDK.Native.GameInterop;

namespace SLForge.SDK.Native;

internal partial struct PoseNative
{
    internal static PoseNative From(ObjectPose value) => new()
    {
        X = value.Position.X,
        Y = value.Position.Y,
        Z = value.Position.Z,
        Qx = value.Rotation.X,
        Qy = value.Rotation.Y,
        Qz = value.Rotation.Z,
        Qw = value.Rotation.W,
        Sx = value.Scale.X,
        Sy = value.Scale.Y,
        Sz = value.Scale.Z
    };
}

internal partial struct PrimitiveNative
{
    internal static PrimitiveNative From(PrimitiveSettings value) => new()
    {
        Pose = PoseNative.From(value.Pose),
        R = value.Color.X,
        G = value.Color.Y,
        B = value.Color.Z,
        A = value.Color.W,
        Shape = (int)value.Shape,
        Flags = (uint)value.Flags
    };
}

public static unsafe partial class SlForgeGame
{
    private static WorldApiNative worldApi;
    private static int worldApiReady;

    /// <summary>Indicates host support for world operations, not permission to access live state.</summary>
    public static bool HasWorldApiV1 => System.Threading.Volatile.Read(ref worldApiReady) != 0;

    internal static void SetWorldApi(WorldApiNative api)
    {
        Ensure();
        ValidateRequiredSlots(in api);
        worldApi = api;
        System.Threading.Volatile.Write(ref worldApiReady, 1);
    }

    internal static void ResetWorldApi()
    {
        System.Threading.Volatile.Write(ref worldApiReady, 0);
        worldApi = default;
    }

    private static void EnsureWorldApi()
    {
        Ensure();
        if (!HasWorldApiV1)
        {
            throw new NotSupportedException("Host lacks SLForge world extension V1");
        }
    }

    internal static bool SetAttachments(EntityHandle player, ushort serial, ulong generation, uint code, out uint actual)
    {
        EnsureWorldApi();
        uint value = 0;
        bool ok = Accepted(worldApi.Attachments(Api.Ctx, player, serial, generation, code, &value));
        actual = value;
        return ok;
    }

    internal static bool SetDoorLock(DoorSnapshot door, DoorLockReason reason, bool enabled)
    {
        EnsureWorldApi();
        return Accepted(worldApi.DoorLock(Api.Ctx, door.Handle, door.ComponentIndex, (uint)reason, enabled ? 1 : 0));
    }

    internal static bool RepairDoor(DoorSnapshot door)
    {
        EnsureWorldApi();
        return Accepted(worldApi.DoorRepair(Api.Ctx, door.Handle, door.ComponentIndex));
    }

    internal static bool ReadDoorAnimation(DoorSnapshot door, out DoorAnimationSnapshot state)
    {
        EnsureWorldApi();
        float progress = 0, exact = 0;
        int trigger = 0;
        bool ok = Accepted(worldApi.DoorAnimation(Api.Ctx, door.Handle, door.ComponentIndex, &progress, &exact, &trigger));
        state = ok ? new(progress, exact, trigger != 0) : default;
        return ok;
    }

    static void Finite(float value, string name)
    {
        if (!float.IsFinite(value))
        {
            throw new ArgumentOutOfRangeException(name);
        }
    }

    static void Finite(Vector3 value, string name)
    {
        Finite(value.X, name);
        Finite(value.Y, name);
        Finite(value.Z, name);
    }

    static void Finite(Vector4 value, string name)
    {
        Finite(value.X, name);
        Finite(value.Y, name);
        Finite(value.Z, name);
        Finite(value.W, name);
    }

    static void Finite(ObjectPose pose, string name)
    {
        Finite(pose.Position, name);
        Finite(pose.Scale, name);
        Finite(pose.Rotation.X, name);
        Finite(pose.Rotation.Y, name);
        Finite(pose.Rotation.Z, name);
        Finite(pose.Rotation.W, name);
        if (pose.Rotation.LengthSquared() <= 0)
        {
            throw new ArgumentOutOfRangeException(name, "Rotation quaternion must be non-zero");
        }
    }

    internal static bool SetRoomColor(RoomSnapshot room, Vector4 color)
    {
        EnsureWorldApi();
        Finite(color, nameof(color));
        float* values = stackalloc float[4] { color.X, color.Y, color.Z, color.W };
        return Accepted(worldApi.RoomColor(Api.Ctx, room.WorldId, room.Index, values));
    }

    internal static bool SpawnPickup(ItemTypeId type, Vector3 position, Quaternion rotation, Vector3 scale, out GameObject obj)
    {
        EnsureWorldApi();
        if ((int)type < 0)
        {
            throw new ArgumentOutOfRangeException(nameof(type));
        }
        Finite(new ObjectPose(position, rotation, scale), nameof(position));
        var pose = PoseNative.From(new(position, rotation, scale));
        EntityHandle handle = default;
        bool ok = Accepted(worldApi.PickupSpawn(Api.Ctx, (int)type, &pose, &handle));
        obj = ok ? new(handle) : default;
        if (ok)
        {
            PluginObjectTracker.TrackPickup(handle);
        }
        return ok;
    }

    internal static bool DestroyPickup(EntityHandle handle)
    {
        EnsureWorldApi();
        bool ok = Accepted(worldApi.PickupDestroy(Api.Ctx, handle));
        if (ok)
        {
            PluginObjectTracker.UntrackPickup(handle);
        }
        return ok;
    }

    internal static bool SpawnPrimitive(PrimitiveSettings settings, out GameObject obj)
    {
        EnsureWorldApi();
        Finite(settings.Pose, nameof(settings));
        Finite(settings.Color, nameof(settings));
        var value = PrimitiveNative.From(settings);
        EntityHandle handle = default;
        bool ok = Accepted(worldApi.PrimitiveSpawn(Api.Ctx, &value, &handle));
        obj = ok ? new(handle) : default;
        if (ok)
        {
            PluginObjectTracker.TrackPrimitiveToy(handle);
        }
        return ok;
    }

    internal static bool TransformToy(EntityHandle handle, ObjectPose pose)
    {
        EnsureWorldApi();
        Finite(pose, nameof(pose));
        var value = PoseNative.From(pose);
        return Accepted(worldApi.ToyTransform(Api.Ctx, handle, &value));
    }

    internal static bool DestroyToy(EntityHandle handle)
    {
        EnsureWorldApi();
        bool ok = Accepted(worldApi.ToyDestroy(Api.Ctx, handle));
        if (ok)
        {
            PluginObjectTracker.UntrackPrimitiveToy(handle);
        }
        return ok;
    }

    internal static bool ColorToy(EntityHandle handle, Vector4 color)
    {
        EnsureWorldApi();
        Finite(color, nameof(color));
        float* values = stackalloc float[4] { color.X, color.Y, color.Z, color.W };
        return Accepted(worldApi.ToyColor(Api.Ctx, handle, values));
    }

    internal static bool TextToy(EntityHandle handle, string text)
    {
        EnsureWorldApi();
        ArgumentNullException.ThrowIfNull(text);
        if (text.Contains('\0'))
        {
            throw new ArgumentException("NUL is not allowed", nameof(text));
        }
        byte[] bytes = GameText.Encode(text, 4096, nameof(text));
        byte empty = 0;
        fixed (byte* ptr = bytes)
            return Accepted(worldApi.ToyText(Api.Ctx, handle, bytes.Length == 0 ? &empty : ptr, bytes.Length));
    }

    internal static bool SpawnPrivatePrimitive(EntityHandle player, PrimitiveSettings settings, out ClientVisual visual)
    {
        EnsureWorldApi();
        Finite(settings.Pose, nameof(settings));
        Finite(settings.Color, nameof(settings));
        var value = PrimitiveNative.From(settings);
        PrivateVisualNative id = default;
        bool ok = Accepted(worldApi.PrivateSpawn(Api.Ctx, player, &value, &id));
        visual = ok ? new(id, player) : default;
        if (ok)
        {
            PluginObjectTracker.TrackPrivateVisual(player, id);
        }
        return ok;
    }

    internal static bool UpdatePrivatePrimitive(PrivateVisualNative id, ObjectPose pose, Vector4 color)
    {
        EnsureWorldApi();
        Finite(pose, nameof(pose));
        Finite(color, nameof(color));
        var value = PoseNative.From(pose);
        float* values = stackalloc float[4] { color.X, color.Y, color.Z, color.W };
        return Accepted(worldApi.PrivateUpdate(Api.Ctx, id, &value, values));
    }

    internal static bool DestroyPrivatePrimitive(PrivateVisualNative id)
    {
        EnsureWorldApi();
        bool ok = Accepted(worldApi.PrivateDestroy(Api.Ctx, id));
        if (ok)
        {
            PluginObjectTracker.UntrackPrivateVisual(id);
        }
        return ok;
    }
}
