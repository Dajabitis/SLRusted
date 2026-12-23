using System.Collections;
using System.Reflection;
using System.Text.Json;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

/// <summary>
/// Q-05 witness-only fixture. It registers a real NextGen pre-damage handler and
/// an after-damage observer on the live host, then preserves an authentic legacy
/// Hurting subscriber. Registration goes through the host's existing public bridge;
/// the fixture only uses reflection to find the live host, because plugins have no
/// supported GameHost registration route yet. This is not production registration.
/// </summary>
public sealed class NextGenNativeWitness : Plugin
{
    private static long sequence;

    public override void OnEnabled()
    {
        try
        {
            Events.Player.Hurting(hit =>
            {
                double seen = hit.Damage;
                if (Math.Abs(seen - 10f) <= 1e-4f)
                {
                    Emit(new { phase = "legacy-unexpected", seed = seen, seq = Next() });
                    return;
                }
                if (Math.Abs(seen - 8f) > 1e-4f) return;
                hit.Damage = 5f;
                Emit(new { phase = "legacy", seed = 8.0, next = 5.0, seq = Next() });
            });
            RegisterNativeSeam();
        }
        catch (Exception ex)
        {
            Emit(new { phase = "error", detail = ex.ToString() });
            throw;
        }
    }

    private static void RegisterNativeSeam()
    {
        Assembly hostAssembly = AppDomain.CurrentDomain.GetAssemblies()
            .FirstOrDefault(a => string.Equals(a.GetName().Name, "SLForge.Host.Game", StringComparison.Ordinal))
            ?? throw new InvalidOperationException("witness-only seam: live SLForge.Host.Game assembly not found");
        Type ownerType = hostAssembly.GetType("SLForge.Greenfield.Game.ManagedEventOwner", throwOnError: true)!;
        FieldInfo ownersField = ownerType.GetField("owners", BindingFlags.Static | BindingFlags.NonPublic)
            ?? throw new MissingFieldException(ownerType.FullName, "owners");
        FieldInfo installedHostField = ownerType.GetField("installedHost", BindingFlags.Instance | BindingFlags.NonPublic)
            ?? throw new MissingFieldException(ownerType.FullName, "installedHost");
        object? owners = ownersField.GetValue(null)
            ?? throw new InvalidOperationException("witness-only seam: no live owner dictionary on this thread");
        PropertyInfo valuesProperty = owners.GetType().GetProperty("Values")
            ?? throw new InvalidOperationException("witness-only seam: ManagedEventOwner.owners has no Values property");
        IEnumerable? ownersView = valuesProperty.GetValue(owners) as IEnumerable
            ?? throw new InvalidOperationException("witness-only seam: ManagedEventOwner.owners is not enumerable");

        object? bridge = null;
        object? after = null;
        foreach (object owner in ownersView)
        {
            object? host = installedHostField.GetValue(owner);
            if (host is null) continue;
            Type hostType = host.GetType();
            object? candidate = hostType.GetProperty("NextGenBeforeDamage", BindingFlags.Instance | BindingFlags.Public)?.GetValue(host);
            if (candidate is null) continue;
            bridge = candidate;
            after = hostType.GetProperty("NextGenAfterDamage", BindingFlags.Instance | BindingFlags.Public)?.GetValue(host);
            break;
        }
        if (bridge is null)
            throw new InvalidOperationException("witness-only seam: SLFORGE_NEXTGEN_BEFORE_DAMAGE is not active on the live host");
        if (after is null)
            throw new InvalidOperationException("witness-only seam: the host has no NextGen AfterDamage route");

        Type bridgeType = bridge.GetType();
        Type eventOwnerType = bridgeType.Assembly.GetType("SLForge.NextGen.Runtime.Events.EventOwner", throwOnError: true)!;
        object eventOwner = Activator.CreateInstance(eventOwnerType, new object[] { "q05-native-witness", 1L })
            ?? throw new InvalidOperationException("witness-only seam: could not create the NextGen event owner");

        MethodInfo register = bridgeType.GetMethods(BindingFlags.Instance | BindingFlags.Public)
            .Single(method => method.Name == "Register" && method.GetParameters().Length == 5);
        Type preDelegateType = register.GetParameters()[1].ParameterType;
        Type preArgsType = preDelegateType.GetGenericArguments().Single();
        Delegate pre = CreateHandler(preDelegateType, preArgsType, nameof(OnPre));
        register.Invoke(bridge, new object?[] { eventOwner, pre, 0, "q05-nextgen-pre", "q05-witness" });

        object bus = bridgeType.GetProperty("Bus", BindingFlags.Instance | BindingFlags.Public)?.GetValue(bridge)
            ?? throw new InvalidOperationException("witness-only seam: the bridge has no NextGen bus");
        MethodInfo subscribe = bus.GetType().GetMethods(BindingFlags.Instance | BindingFlags.Public)
            .Single(method => method.Name == "SubscribeAfterDamage" && method.GetParameters().Length == 4);
        Type postDelegateType = subscribe.GetParameters()[1].ParameterType;
        Type postArgsType = postDelegateType.GetGenericArguments().Single();
        Delegate post = CreateHandler(postDelegateType, postArgsType, nameof(OnPost));
        subscribe.Invoke(bus, new object?[] { eventOwner, post, 0, "q05-nextgen-after" });

        Emit(new { phase = "ready", nextGen = true, after = true, seq = Next() });
    }

    private static Delegate CreateHandler(Type delegateType, Type argsType, string methodName)
    {
        MethodInfo open = typeof(NextGenNativeWitness).GetMethod(methodName, BindingFlags.Static | BindingFlags.NonPublic)
            ?? throw new MissingMethodException(typeof(NextGenNativeWitness).FullName, methodName);
        return Delegate.CreateDelegate(delegateType, open.MakeGenericMethod(argsType))
            ?? throw new InvalidOperationException($"witness-only seam: could not bind {methodName}");
    }

    private static void OnPre<T>(T args)
    {
        try
        {
            object value = args!;
            Type type = value.GetType();
            PropertyInfo amountProperty = type.GetProperty("Amount")
                ?? throw new MissingMemberException(type.FullName, "Amount");
            PropertyInfo originalProperty = type.GetProperty("OriginalAmount")
                ?? throw new MissingMemberException(type.FullName, "OriginalAmount");
            string damageId = type.GetProperty("DamageId")?.GetValue(value) as string ?? "";
            double original = (double)(originalProperty.GetValue(value) ?? throw new InvalidOperationException("pre original missing"));
            double seed = (double)(amountProperty.GetValue(value) ?? throw new InvalidOperationException("pre amount missing"));
            if (Math.Abs(original - 10.0) > 1e-9 || Math.Abs(seed - 10.0) > 1e-9) return;
            amountProperty.SetValue(value, 8.0);
            Emit(new { phase = "pre", damageId, original, next = 8.0, seq = Next() });
        }
        catch (Exception ex)
        {
            Emit(new { phase = "error", detail = ex.ToString() });
            throw;
        }
    }

    private static void OnPost<T>(T args)
    {
        try
        {
            object value = args!;
            Type type = value.GetType();
            string damageId = type.GetProperty("DamageId")?.GetValue(value) as string ?? "";
            double original = (double)(type.GetProperty("OriginalAmount")?.GetValue(value)
                ?? throw new InvalidOperationException("post original missing"));
            double applied = (double)(type.GetProperty("AppliedAmount")?.GetValue(value)
                ?? throw new InvalidOperationException("post applied missing"));
            Emit(new { phase = "post", damageId, original, applied, seq = Next() });
        }
        catch (Exception ex)
        {
            Emit(new { phase = "error", detail = ex.ToString() });
            throw;
        }
    }

    private static long Next() => Interlocked.Increment(ref sequence);

    private static void Emit(object payload) =>
        Console.WriteLine("SLFORGE_NEXTGEN_Q05_MANAGED=" + JsonSerializer.Serialize(payload));
}
