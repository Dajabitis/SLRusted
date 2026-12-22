namespace SLForge.SDK.Plugin;

public abstract partial class Plugin
{
    /// <summary>Notifies host interest publishers when an interest-gated channel changes.</summary>
    internal event Action? DamageInterestChanged;

    internal PluginEventSubscriptions EventChannels => subscriptions;

    internal void DispatchBeforeRoleChangeTyped(BeforeRoleChangeEvent value) =>
        subscriptions.DispatchBeforeRoleChange(value, beforeRoleError);

    internal void DispatchDamageTyped(BeforeDamageEvent value) =>
        subscriptions.DispatchDamage(value, damageError);

    internal void DispatchConnectionOpeningTyped(ConnectionOpeningEvent value) =>
        subscriptions.DispatchConnectionOpening(value, connectionOpeningError);

    internal void DispatchBeforeCustomEffectAppliedTyped(BeforeCustomEffectAppliedEvent value) =>
        subscriptions.DispatchBeforeCustomEffectApplied(value, beforeCustomEffectAppliedError);
}
