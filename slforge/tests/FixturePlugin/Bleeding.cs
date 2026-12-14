using System.IO;
using SLForge.SDK.Features.Effects;
using SLForge.SDK.Plugin;

public sealed class BleedingPlugin : Plugin
{
    public override void OnEnabled()
    {
        Directory.CreateDirectory(DataDirectory!);
        OnServerReady(() => CustomEffects.Register<Bleeding>());
        OnItemUsed<MedicalInjector>(ev => ev.Player.Effects.Apply<Bleeding>(duration: 1.25f, intensity: 2));
    }

    public override void OnDisabled() { }
}

public sealed class Bleeding : CustomEffect
{
    public override string Id => "public:bleeding";
    public override float TickInterval => 0.5f;

    public override void OnApplied()
    {
        Player.Broadcast("You are bleeding!");
        Record("bleed-applied");
    }

    public override void OnTick()
    {
        Player.Damage(5 * Intensity);
        Record("bleed-tick");
    }

    public override void OnRemoved()
    {
        if (TryGetPlayer(out var player)) player.Broadcast("Bleeding stopped.");
        Record("bleed-removed");
    }

    // Only the acceptance fixture needs receipts.
    void Record(string message) => File.AppendAllText(Path.Combine(Plugin.DataDirectory!, "dx.log"), message + "\n");
}
