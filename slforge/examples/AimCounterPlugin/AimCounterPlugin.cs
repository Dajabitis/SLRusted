using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

namespace Example;

public sealed class AimCounterPlugin : Plugin
{
    public int AimStarts { get; private set; }

    public override void OnEnabled()
    {
        Events.Subscribe(PluginNotifications.FirearmAdsChanged, CountAimStart);
    }

    private void CountAimStart(FirearmAdsChangedEvent change)
    {
        if (change.Aimed)
        {
            AimStarts++;
        }
    }
}
