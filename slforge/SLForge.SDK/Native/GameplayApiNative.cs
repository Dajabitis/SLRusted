using System.Runtime.InteropServices;

namespace SLForge.SDK.Native;

public static unsafe partial class SlForgeGame
{
    private static GameplayApiNative gameplayApi;
    private static int gameplayApiReady;
    public static bool HasGameplayApiV1 => System.Threading.Volatile.Read(ref gameplayApiReady) != 0;

    internal static void SetGameplayApi(GameplayApiNative api)
    {
        Ensure();
        if (api.SetRole == null ||
            api.AddHealth == null ||
            api.Kill == null ||
            api.GiveItem == null ||
            api.SelectItem == null ||
            api.RemoveFirstItem == null ||
            api.Strip == null ||
            api.EffectIntensity == null ||
            api.SetEffect == null ||
            api.ClearEffects == null ||
            api.Firearm == null ||
            api.Pickups == null ||
            api.Rooms == null ||
            api.CurrentRoom == null ||
            api.RoomBlackout == null ||
            api.Doors == null ||
            api.SetDoorOpen == null ||
            api.Round == null ||
            api.RoundLock == null ||
            api.ForceStart == null ||
            api.Waves == null ||
            api.ForceWave == null ||
            api.Toys == null ||
            api.Warhead == null ||
            api.CombatStats == null ||
            api.Broadcast == null ||
            api.TargetBroadcast == null ||
            api.Damage == null ||
            api.Raycast == null ||
            api.Hitboxes == null ||
            api.CenterOfMass == null ||
            api.RaycastPlayers == null ||
            api.WarheadStart == null ||
            api.WarheadCancel == null ||
            api.WarheadForceTime == null ||
            api.WarheadSetLocked == null ||
            api.WarheadSetEnabled == null ||
            api.ElevatorSend == null ||
            api.ElevatorSetLock == null ||
            api.CassieEnqueue == null ||
            api.CassieClear == null ||
            api.CassiePending == null ||
            api.RoundCancelEnding == null ||
            api.IntercomSetState == null ||
            api.EngageAllGenerators == null ||
            api.PlayerSetScale == null ||
            api.PlayerSetGravity == null ||
            api.PlayerSetAdminFlag == null ||
            api.PlayerMuteFlags == null ||
            api.PlayerSetMuteFlags == null ||
            api.PlayerDisarm == null ||
            api.PlayerRelease == null ||
            api.DropItem == null ||
            api.PlayerScale == null ||
            api.PlayerGravity == null ||
            api.PlayerAdminFlags == null ||
            api.IntercomState == null ||
            api.CustomItemRegister == null ||
            api.CustomItemUnregisterOwner == null ||
            api.CustomItemSpawnPlayer == null ||
            api.CustomItemSpawnWorld == null ||
            api.CustomItemSetState == null ||
            api.CustomItemGetState == null ||
            api.CustomItemDestroy == null ||
            api.CustomItemTypeOf == null ||
            api.CustomItemUnregisterType == null ||
            api.CustomEffectRegister == null ||
            api.CustomEffectUnregisterOwner == null ||
            api.CustomEffectUnregisterType == null ||
            api.CustomEffectApply == null ||
            api.CustomEffectRemove == null ||
            api.CustomEffectInfo == null ||
            api.CustomEffectSetState == null ||
            api.CustomEffectUpdateParams == null ||
            api.CustomEffectList == null)
            throw new ArgumentException("Incomplete gameplay extension", nameof(api));
        gameplayApi = api;
        System.Threading.Volatile.Write(ref gameplayApiReady, 1);
    }
    internal static void ResetGameplayApi()
    {
        System.Threading.Volatile.Write(ref gameplayApiReady, 0);
        gameplayApi = default;
    }
    private static void EnsureGameplayApi()
    {
        Ensure();
        if (!HasGameplayApiV1) throw new NotSupportedException("Host lacks SLForge gameplay extension V1");
    }
}
