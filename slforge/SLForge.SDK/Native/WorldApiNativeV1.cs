using System.Numerics;
using System.Runtime.InteropServices;
using System.Text;

namespace SLForge.SDK;

internal partial struct PoseNativeV1
{
    internal static PoseNativeV1 From(ObjectPose value) => new() {
        X=value.Position.X, Y=value.Position.Y, Z=value.Position.Z,
        Qx=value.Rotation.X, Qy=value.Rotation.Y, Qz=value.Rotation.Z, Qw=value.Rotation.W,
        Sx=value.Scale.X, Sy=value.Scale.Y, Sz=value.Scale.Z
    };
}

internal partial struct PrimitiveNativeV1
{
    internal static PrimitiveNativeV1 From(PrimitiveSettings value) => new() {
        Pose=PoseNativeV1.From(value.Pose), R=value.Color.X, G=value.Color.Y, B=value.Color.Z,
        A=value.Color.W, Shape=(int)value.Shape, Flags=(uint)value.Flags
    };
}

public static unsafe partial class SlForgeGame
{
    private static WorldApiNativeV1 worldApi;
    private static int worldApiReady;
    public static bool HasWorldApiV1 => System.Threading.Volatile.Read(ref worldApiReady) != 0;

    internal static void SetWorldApi(WorldApiNativeV1 api)
    {
        Ensure();
        if (api.Attachments == null ||
            api.DoorLock == null ||
            api.DoorRepair == null ||
            api.DoorAnimation == null ||
            api.RoomColor == null ||
            api.PickupSpawn == null ||
            api.PickupDestroy == null ||
            api.PrimitiveSpawn == null ||
            api.ToyTransform == null ||
            api.ToyDestroy == null ||
            api.ToyColor == null ||
            api.ToyText == null ||
            api.PrivateSpawn == null ||
            api.PrivateUpdate == null ||
            api.PrivateDestroy == null)
            throw new ArgumentException("Incomplete world extension", nameof(api));
        worldApi=api;
        System.Threading.Volatile.Write(ref worldApiReady,1);
    }
    internal static void ResetWorldApi()
    {
        System.Threading.Volatile.Write(ref worldApiReady,0);
        worldApi=default;
    }
    private static void EnsureWorldApi()
    {
        Ensure();
        if (!HasWorldApiV1) throw new NotSupportedException("Host lacks SLForge world extension V1");
    }
    internal static bool SetAttachments(EntityHandle player, ushort serial, uint code, out uint actual)
    {
        EnsureWorldApi(); uint value=0;
        bool ok=Accepted(worldApi.Attachments(Api.Ctx,player,serial,code,&value));
        actual=value; return ok;
    }
    internal static bool SetDoorLock(DoorSnapshot door, DoorLockReason reason, bool enabled)
    { EnsureWorldApi(); return Accepted(worldApi.DoorLock(Api.Ctx,door.Handle,door.ComponentIndex,(uint)reason,enabled?1:0)); }
    internal static bool RepairDoor(DoorSnapshot door)
    { EnsureWorldApi(); return Accepted(worldApi.DoorRepair(Api.Ctx,door.Handle,door.ComponentIndex)); }
    internal static bool ReadDoorAnimation(DoorSnapshot door, out DoorAnimationSnapshot state)
    {
        EnsureWorldApi(); float progress=0, exact=0; int trigger=0;
        bool ok=Accepted(worldApi.DoorAnimation(Api.Ctx,door.Handle,door.ComponentIndex,&progress,&exact,&trigger));
        state=ok?new(progress,exact,trigger!=0):default; return ok;
    }
    internal static bool SetRoomColor(RoomSnapshot room, Vector4 color)
    {
        EnsureWorldApi(); float* values=stackalloc float[4]{color.X,color.Y,color.Z,color.W};
        return Accepted(worldApi.RoomColor(Api.Ctx,room.WorldId,room.Index,values));
    }
    internal static bool SpawnPickup(ItemTypeId type, Vector3 position, Quaternion rotation, out GameObject obj)
    {
        EnsureWorldApi(); var pose=PoseNativeV1.From(new(position,rotation,Vector3.One)); EntityHandle handle=default;
        bool ok=Accepted(worldApi.PickupSpawn(Api.Ctx,(int)type,&pose,&handle)); obj=ok?new(handle):default; return ok;
    }
    internal static bool DestroyPickup(EntityHandle handle)
    { EnsureWorldApi(); return Accepted(worldApi.PickupDestroy(Api.Ctx,handle)); }
    internal static bool SpawnPrimitive(PrimitiveSettings settings, out GameObject obj)
    {
        EnsureWorldApi(); var value=PrimitiveNativeV1.From(settings); EntityHandle handle=default;
        bool ok=Accepted(worldApi.PrimitiveSpawn(Api.Ctx,&value,&handle)); obj=ok?new(handle):default; return ok;
    }
    internal static bool TransformToy(EntityHandle handle,ObjectPose pose)
    { EnsureWorldApi(); var value=PoseNativeV1.From(pose); return Accepted(worldApi.ToyTransform(Api.Ctx,handle,&value)); }
    internal static bool DestroyToy(EntityHandle handle)
    { EnsureWorldApi(); return Accepted(worldApi.ToyDestroy(Api.Ctx,handle)); }
    internal static bool ColorToy(EntityHandle handle,Vector4 color)
    {
        EnsureWorldApi(); float* values=stackalloc float[4]{color.X,color.Y,color.Z,color.W};
        return Accepted(worldApi.ToyColor(Api.Ctx,handle,values));
    }
    internal static bool TextToy(EntityHandle handle,string text)
    {
        EnsureWorldApi(); ArgumentNullException.ThrowIfNull(text);
        if(text.Contains('\0')) throw new ArgumentException("NUL is not allowed",nameof(text));
        byte[] bytes=new UTF8Encoding(false,true).GetBytes(text);
        if(bytes.Length>4096) throw new ArgumentOutOfRangeException(nameof(text));
        byte empty=0;
        fixed(byte* ptr=bytes) return Accepted(worldApi.ToyText(Api.Ctx,handle,bytes.Length==0?&empty:ptr,bytes.Length));
    }
    internal static bool SpawnPrivatePrimitive(EntityHandle player,PrimitiveSettings settings,out ClientVisual visual)
    {
        EnsureWorldApi(); var value=PrimitiveNativeV1.From(settings); PrivateVisualNativeV1 id=default;
        bool ok=Accepted(worldApi.PrivateSpawn(Api.Ctx,player,&value,&id)); visual=ok?new(id,player):default; return ok;
    }
    internal static bool UpdatePrivatePrimitive(PrivateVisualNativeV1 id,ObjectPose pose,Vector4 color)
    {
        EnsureWorldApi(); var value=PoseNativeV1.From(pose); float* values=stackalloc float[4]{color.X,color.Y,color.Z,color.W};
        return Accepted(worldApi.PrivateUpdate(Api.Ctx,id,&value,values));
    }
    internal static bool DestroyPrivatePrimitive(PrivateVisualNativeV1 id)
    { EnsureWorldApi(); return Accepted(worldApi.PrivateDestroy(Api.Ctx,id)); }
}
