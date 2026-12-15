using SLForge.SDK.Plugin;

namespace SLForge.InProcess;

sealed unsafe partial class PluginManager
{
    sealed record EnabledMedkitStartAdmission(
        ulong Token,
        Context Scope,
        object Generation,
        Func<MedkitStartAdmission, MedkitStartDecision> Decide);

    delegate* unmanaged[Cdecl]<nuint, ulong, uint, int, int> medkitStartRegistrar;
    nuint medkitStartContext;
    ulong nextMedkitStartToken;
    EnabledMedkitStartAdmission? medkitStartPolicy;

    internal int SetMedkitStartBridge(uint schema, nuint bytes, IntPtr callback, nuint context)
    {
        CheckLifecycle();
        if (schema != MedkitStartAdmission.Schema || bytes != (nuint)IntPtr.Size ||
            callback == IntPtr.Zero || context == 0 || medkitStartRegistrar != null)
            return 1;

        medkitStartContext = context;
        medkitStartRegistrar = (delegate* unmanaged[Cdecl]<nuint, ulong, uint, int, int>)callback.ToPointer();
        return 0;
    }

    void RegisterMedkitStartAdmission(Context scope,
        Func<MedkitStartAdmission, MedkitStartDecision> handler)
    {
        CheckLifecycle();
        if (!scope.Active || !scope.Registering || scope.GenerationTag is not { } generation ||
            !ReferenceEquals(SlForgeNative.SubscriptionTag, generation))
            throw new InvalidOperationException("Expired Medkit start-admission registration");

        if (medkitStartRegistrar == null)
            throw new NotSupportedException("Medkit start admission bridge V1 is unavailable");
        if (medkitStartPolicy is not null)
            throw new InvalidOperationException("A Medkit start-admission policy already owns this target");

        ulong token = checked(++nextMedkitStartToken);
        var candidate = new EnabledMedkitStartAdmission(token, scope, generation, handler);
        int status = medkitStartRegistrar(medkitStartContext, token, MedkitStartAdmission.Schema, 1);
        if (status != 0)
            throw new InvalidOperationException(status == 4
                ? "A Medkit start-admission policy already owns this target"
                : $"Medkit start-admission registration rejected (status {status})");

        medkitStartPolicy = candidate;
    }

    void EndMedkitStartAdmissionScope(object generation)
    {
        var policy = medkitStartPolicy;
        if (policy is null || !ReferenceEquals(policy.Generation, generation)) return;

        // Always stop managed dispatch before asking Rust to release this
        // exact lease, including failed OnEnabled and normal OnDisabled.
        medkitStartPolicy = null;
        _ = medkitStartRegistrar(medkitStartContext, policy.Token, MedkitStartAdmission.Schema, 0);
    }

    bool IsCurrentMedkitStartPolicy(EnabledMedkitStartAdmission policy) =>
        ReferenceEquals(medkitStartPolicy, policy) &&
        policy.Scope.Active && ReferenceEquals(policy.Scope.GenerationTag, policy.Generation) &&
        plugins.TryGetValue(policy.Scope.Id, out var loaded) &&
        ReferenceEquals(loaded.Scope, policy.Scope) &&
        ReferenceEquals(loaded.GenerationTag, policy.Generation);

    internal int InvokeMedkitStart(ulong token, int connection, ulong incarnation, uint serial, int bleeding)
    {
        CheckLifecycle();
        var policy = medkitStartPolicy;
        if (policy is null || token == 0 || token != policy.Token ||
            !IsCurrentMedkitStartPolicy(policy) || connection < 0 ||
            incarnation == 0 || serial is 0 or > ushort.MaxValue || bleeding is < 0 or > byte.MaxValue)
            return -1;

        long started = System.Diagnostics.Stopwatch.GetTimestamp();
        dispatchDepth++;
        try
        {
            using var phase = MedkitStartPolicyPhase.Enter();
            using var tag = new TagScope(policy.Generation);
            var request = new MedkitStartAdmission(connection, incarnation, serial, (byte)bleeding);
            var answer = policy.Decide(request);
            if (!IsCurrentMedkitStartPolicy(policy)) return -1;
            return answer switch
            {
                MedkitStartDecision.UseVanilla => 0,
                MedkitStartDecision.DenyStart => 1,
                _ => -1,
            };
        }
        finally
        {
            dispatchDepth--;
            Measure(policy.Scope.Id, "medkit_start_admission", started);
        }
    }
}
