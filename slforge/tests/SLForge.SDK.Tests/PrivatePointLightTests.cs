using System.Numerics;
using SLForge.SDK.Native;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;
using SLForge.SDK;

internal static unsafe partial class Program
{
    static void PrivatePointLightCapabilityTests()
    {
        SlForgeGame.SetApi(CreateTable());
        SlForgeGame.SetWorldApi(WorldTable());
        Check(sizeof(WorldApiNative) == 15 * IntPtr.Size, "WorldApiV1 remains fifteen pointers");
        Check(sizeof(PrivatePointLightApiNative) == 3 * IntPtr.Size, "independent optional table");
        Check(sizeof(PrivatePointLightNative) == 24 && sizeof(PointLightStateNative) == 36,
            "light record layout");
        Expect<ArgumentException>(() => SlForgeGame.SetPrivatePointLightApi(default));
        Check(SlForgeGame.HasWorldApiV1 && !ClientWorld.SupportsPrivatePointLights,
            "old world capability, absent optional light handshake");

        var beforeShape = lastPrimShape;
        var beforeViewer = lastPrivPlayer;
        var tag = new object();
        SlForgeNative.SubscriptionTag = tag;
        try
        {
            PluginObjectTracker.BeginPointLightScope(tag);
            var view = new ClientWorld(new EntityHandle(20, 1));
            var state = new PointLightSettings(Vector3.Zero, Vector4.One, 2, 6);
            Check(!view.TrySpawnPointLight(state, out var light) && !light.IsAssigned,
                "absent optional host leaf refuses before creating a light");
            Check(!light.TryUpdate(state) && !light.TryDestroy(), "unsupported default cannot mutate");
            Check(lastPrimShape == beforeShape && lastPrivPlayer == beforeViewer,
                "no global or private primitive fallback");
        }
        finally
        {
            PluginObjectTracker.EndPointLightScope(tag);
            SlForgeNative.SubscriptionTag = null;
        }
    }
}
