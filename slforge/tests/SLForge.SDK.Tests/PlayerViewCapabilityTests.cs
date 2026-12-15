using System.Numerics;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.SDK;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Native;

internal static unsafe partial class Program
{
    static void PlayerViewCapabilityTests()
    {
        SlForgeGame.SetApi(CreateTable());
        SlForgeGame.SetWorldApi(WorldTable());
        var movement = new Movement(new EntityHandle(ConnectionId, playerGeneration));
        Check(sizeof(PlayerViewApiNative) == IntPtr.Size && sizeof(PlayerViewPositionNative) == 12,
            "optional view leaf layout");
        Check(sizeof(WorldApiNative) == 15 * IntPtr.Size && SlForgeGame.HasWorldApiV1,
            "old world extension remains available");
        Check(!Movement.SupportsEffectiveViewPosition &&
            !movement.TryGetEffectiveViewPosition(out Vector3 absent) && absent == Vector3.Zero,
            "an older host without the view leaf has no implicit stored-position fallback");
        Expect<ArgumentException>(() => SlForgeGame.SetPlayerViewApi(default));
        Check(!Movement.SupportsEffectiveViewPosition, "an incomplete leaf is not published");
        SlForgeGame.SetPlayerViewApi(new PlayerViewApiNative { EffectivePosition = &UnavailableView });
        Check(Movement.SupportsEffectiveViewPosition && !movement.TryGetEffectiveViewPosition(out _),
            "supported read can reject an unready viewer");
        SlForgeGame.SetApi(CreateTable());
        Check(!Movement.SupportsEffectiveViewPosition, "base rebind retires the old view slot");
        SlForgeGame.SetPlayerViewApi(new PlayerViewApiNative { EffectivePosition = &UnavailableView });
        SlForgeGame.Reset();
        Check(!Movement.SupportsEffectiveViewPosition && !movement.TryGetEffectiveViewPosition(out _),
            "reset clears the optional leaf");
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    static int UnavailableView(IntPtr _, EntityHandle __, PlayerViewPositionNative* ___) => 2;
}
