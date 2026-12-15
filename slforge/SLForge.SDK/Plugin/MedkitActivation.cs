namespace SLForge.SDK.Plugin;

/// <summary>Copied details of one authoritative stock Medkit activation.</summary>
public readonly record struct MedkitActivation(
    int ConnectionId, ulong PlayerIncarnation, uint Serial,
    float VanillaInstantHeal, bool VanillaCleanses);

public enum MedkitDecision
{
    UseVanilla = 0,
    /// <summary>Skip the native heal and cleanse, not use, completion or consumption.</summary>
    SuppressVanillaPayload = 1,
}

/// <summary>One opt-in generation-scoped policy for ordinary Medkits.</summary>
public sealed partial class MedkitActivationHooks
{
    public const string Target = "Medicine.MedkitActivation";
    public const uint Schema = 1;
    internal Action<Func<MedkitActivation, MedkitDecision>>? Register;

    internal MedkitActivationHooks() { }

    /// <summary>
    /// Register in OnEnabled. The decision may not call live game-state methods.
    /// Registration throws if this host lacks the bridge or another plugin owns
    /// the target. Custom items and other medicines are not dispatched here.
    /// </summary>
    public void OnActivation(Func<MedkitActivation, MedkitDecision> policy)
    {
        ArgumentNullException.ThrowIfNull(policy);
        var register = Register ?? throw new InvalidOperationException("Register Medkit policies inside OnEnabled");
        register(policy);
    }
}
