using SLForge.SDK.Plugin;

namespace SLForge.InProcess;

// Separate optional scalar contract; ABI22 and Damage V1 stay unchanged.
sealed unsafe partial class PluginManager
{
    sealed record EnabledMedkitPolicy(
        ulong Token,
        Context Scope,
        Func<MedkitActivation, MedkitDecision> Decide);

    delegate* unmanaged[Cdecl]<nuint, ulong, uint, int, int> medkitRegistrar;
    nuint medkitContext;
    ulong nextMedkitToken;
    EnabledMedkitPolicy? medkitPolicy;

    internal int SetMedkitActivationBridge(uint schema, nuint bytes, IntPtr callback, nuint context)
    {
        CheckLifecycle();
        if (schema != MedkitActivationHooks.Schema || bytes != (nuint)IntPtr.Size ||
            callback == IntPtr.Zero || context == 0 || medkitRegistrar != null)
        {
            return 1;
        }
        medkitContext = context;
        medkitRegistrar = (delegate* unmanaged[Cdecl]<nuint, ulong, uint, int, int>)callback.ToPointer();
        return 0;
    }

    void RegisterMedkitPolicy(Context scope, Func<MedkitActivation, MedkitDecision> handler)
    {
        CheckLifecycle();
        if (!scope.Active || !scope.Registering || scope.GenerationTag is null ||
            !ReferenceEquals(SlForgeNative.SubscriptionTag, scope.GenerationTag))
        {
            throw new InvalidOperationException("Expired Medkit activation registration");
        }
        if (medkitRegistrar == null)
        {
            throw new NotSupportedException("Medkit activation bridge V1 is unavailable");
        }
        if (medkitPolicy is not null)
        {
            throw new InvalidOperationException("A Medkit activation policy already owns this target");
        }

        ulong token = checked(++nextMedkitToken);
        var candidate = new EnabledMedkitPolicy(token, scope, handler);
        int status = medkitRegistrar(medkitContext, token, MedkitActivationHooks.Schema, 1);
        if (status != 0)
        {
            throw new InvalidOperationException(status == 4
                ? "A Medkit activation policy already owns this target"
                : $"Medkit activation policy rejected (status {status})");
        }
        medkitPolicy = candidate;
    }

    void EndMedkitActivationScope(object generation)
    {
        var policy = medkitPolicy;
        if (policy is null || !ReferenceEquals(policy.Scope.GenerationTag, generation)) return;
        // Revoke the callback before OnDisabled, even if the native host detached.
        medkitPolicy = null;
        _ = medkitRegistrar(medkitContext, policy.Token, MedkitActivationHooks.Schema, 0);
    }

    internal int InvokeMedkitActivation(
        ulong token, int connection, ulong incarnation, uint serial, float baseHeal, int baseCleanse)
    {
        CheckLifecycle();
        var policy = medkitPolicy;
        if (policy is null || token != policy.Token || !policy.Scope.Active ||
            !plugins.TryGetValue(policy.Scope.Id, out var loaded) ||
            !ReferenceEquals(loaded.GenerationTag, policy.Scope.GenerationTag) ||
            incarnation == 0 || serial is 0 or > ushort.MaxValue ||
            !float.IsFinite(baseHeal) || baseHeal < 0 || baseCleanse is not (0 or 1))
        {
            return -1;
        }

        long started = System.Diagnostics.Stopwatch.GetTimestamp();
        dispatchDepth++;
        try
        {
            using var tag = new TagScope(policy.Scope.GenerationTag);
            var activation = new MedkitActivation(connection, incarnation, serial, baseHeal, baseCleanse == 1);
            return policy.Decide(activation) switch
            {
                MedkitDecision.UseVanilla => 0,
                MedkitDecision.SuppressVanillaPayload => 1,
                _ => -1,
            };
        }
        finally
        {
            dispatchDepth--;
            Measure(policy.Scope.Id, "medkit_activation", started);
        }
    }
}
