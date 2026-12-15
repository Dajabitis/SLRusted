using System;
using SLForge.SDK.Plugin;

public sealed class MedkitActivationFixture : Plugin
{
    int accepted;

    public override void OnEnabled()
    {
        if (Id == "medkit-expects-unavailable")
        {
            try { Patches.Medkit.OnActivation(Decide); }
            catch (NotSupportedException) { return; }
            throw new InvalidOperationException("Fixture expected an explicit unavailable capability");
        }

        Patches.Medkit.OnActivation(Decide);
        if (Id == "medkit-failed-load")
        {
            throw new InvalidOperationException("Test failed load after acquiring the policy");
        }
    }

    MedkitDecision Decide(MedkitActivation a)
    {
        if (a.ConnectionId != 1 || a.PlayerIncarnation == 0 || a.Serial == 0 ||
            a.VanillaInstantHeal != 65.0f || !a.VanillaCleanses)
        {
            throw new InvalidOperationException("Unexpected copied activation data");
        }
        // Only the first use of each generation suppresses. That makes a
        // stale callback after reload observably different from the new one.
        return Id switch
        {
            "medkit-suppress" or "medkit-conflict" or "medkit-failed-load" =>
                ++accepted == 1 ? MedkitDecision.SuppressVanillaPayload : MedkitDecision.UseVanilla,
            "medkit-invalid" => (MedkitDecision)99,
            "medkit-throw" => throw new InvalidOperationException("Fixture handler exception"),
            _ => throw new InvalidOperationException("Unexpected fixture policy ID"),
        };
    }

    public override void OnDisabled()
    {
        try { Patches.Medkit.OnActivation(Decide); }
        catch (InvalidOperationException) { return; }
        throw new InvalidOperationException("Medkit registration remained open outside OnEnabled");
    }
}
