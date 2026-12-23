using SLForge.SDK;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

namespace Fixtures;

public sealed class StaleHandlePlugin : Plugin
{
    private static Player CachedPlayer; // EXPECT: SLFDEV0003
    private static EntityHandle CachedHandle; // EXPECT: SLFDEV0003
    private static Player? CachedOptionalPlayer; // EXPECT: SLFDEV0003
    private static readonly Player ReadOnlyCache = default; // EXPECT: SLFDEV0003
    private static Player CachedProperty { get; set; } // EXPECT: SLFDEV0003
    private static int FrameCounter;

    private Player _instancePlayer;
    private EntityHandle _instanceHandle;

    public override void OnEnabled()
    {
    }
}
