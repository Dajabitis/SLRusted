using SLForge.SDK.Native;
using SLForge.SDK.Plugin;

namespace SLForge.InProcess;

// Optional V1. Only a fixed registrar and copied scalars cross this boundary;
// never a gameplay object or a user-supplied pointer. Native code owns ordering.
sealed unsafe partial class PluginManager
{
    delegate* unmanaged[Cdecl]<nuint, ulong, uint, int, int, byte*, int, int> damageRegistrar;
    nuint damageContext;
    ulong nextDamageToken;
    readonly Dictionary<ulong, (Context Scope, DamageRegistration Patch)> damagePatches = new();

    internal int SetDamagePatchBridge(uint schema, nuint bytes, IntPtr callback, nuint context)
    {
        CheckLifecycle();
        if (schema != DamagePatches.Schema || bytes != (nuint)IntPtr.Size || callback == IntPtr.Zero ||
            context == 0 || damageRegistrar != null) return 1;
        damageContext = context;
        damageRegistrar = (delegate* unmanaged[Cdecl]<nuint, ulong, uint, int, int, byte*, int, int>)callback.ToPointer();
        return 0;
    }

    void RegisterDamagePatch(Context scope, DamageRegistration patch)
    {
        CheckLifecycle();
        if (!scope.Active || !scope.Registering || scope.GenerationTag is null ||
            !ReferenceEquals(SlForgeNative.SubscriptionTag, scope.GenerationTag))
            throw new InvalidOperationException("Expired damage patch registration");
        if (damageRegistrar == null) throw new NotSupportedException("Damage patch bridge V1 is unavailable");
        byte[] id = System.Text.Encoding.UTF8.GetBytes(patch.Id);
        ulong token = checked(++nextDamageToken);
        damagePatches.Add(token, (scope, patch));
        bool accepted = false;
        try
        {
            int status;
            fixed (byte* bytes = id)
                status = damageRegistrar(damageContext, token, DamagePatches.Schema, patch.Kind,
                    patch.Order, bytes, id.Length);
            if (status != 0)
                throw new InvalidOperationException(status == 4
                    ? $"Duplicate damage patch ID or conflicting replacement: {patch.Id}"
                    : $"Damage patch rejected: {patch.Id} (status {status})");
            accepted = true;
        }
        finally { if (!accepted) damagePatches.Remove(token); }
    }

    void EndDamagePatchScope(object generation)
    {
        if (damagePatches.Count == 0) return;
        var tokens = damagePatches.Where(pair => ReferenceEquals(pair.Value.Scope.GenerationTag, generation))
            .Select(pair => pair.Key).ToArray();
        foreach (ulong token in tokens)
        {
            // Invalidate immediately, even if a detached native host cannot acknowledge removal.
            damagePatches.Remove(token);
            _ = damageRegistrar(damageContext, token, DamagePatches.Schema, 0, 0, null, 0);
        }
    }

    internal int InvokeDamagePatch(ulong token, float amount, float multiplier, float current, float* output)
    {
        CheckLifecycle();
        if (output == null || !damagePatches.TryGetValue(token, out var item) || !item.Scope.Active ||
            !plugins.TryGetValue(item.Scope.Id, out var loaded) ||
            !ReferenceEquals(loaded.GenerationTag, item.Scope.GenerationTag)) return -1;
        var started = System.Diagnostics.Stopwatch.GetTimestamp();
        dispatchDepth++;
        try
        {
            using var tag = new TagScope(item.Scope.GenerationTag);
            var proposed = item.Patch.Handler(new DamageArguments(amount, multiplier), current);
            *output = proposed.Amount; // host checks finiteness, bounds and valid phase before commit
            return proposed.SkipOriginal ? 1 : 0;
        }
        finally
        {
            dispatchDepth--;
            Measure(item.Scope.Id, "damage_patch", started);
        }
    }
}
