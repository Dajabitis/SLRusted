using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int AdminToyInteracted(nint context, AdminToyInteractedPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.FacilityPropsPostEnabled,
            static (notifications, value) => FacilityPropRouteCodecs.AdminToy(notifications, value.Actor,
                value.ToyNetId, value.ColliderId, value.Permitted, value.Destroyed));

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int AudioLogPlaybackStarted(nint context, AudioLogPlaybackStartedPostV1* input) =>
        ScopedNotification(context, input, static owner => owner.FacilityPropsPostEnabled,
            static (notifications, value) => FacilityPropRouteCodecs.AudioLog(notifications, value.AudioLogNetId));
}
