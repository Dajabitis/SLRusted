using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Game;
using SLForge.Host.Loader;
using SLForge.SDK.Plugin;

namespace SLForge.Host.Game;

/// <summary>Publishes the existing scalar gameplay policies for a live plugin generation.</summary>
internal sealed unsafe class GamePolicyRegistry
{
    private const uint MedkitActivationKind = 4;
    private const uint MedkitStartKind = 5;

    [StructLayout(LayoutKind.Sequential)]
    private struct DamageInput
    {
        public float Amount;
        public float Multiplier;
        public float Current;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct MedkitInput
    {
        public ulong Incarnation;
        public int Connection;
        public uint Serial;
        public float Heal;
        public int Flags;
    }

    private delegate int Decide(void* input, float* output);

    private sealed class Registration(PluginGeneration generation, string operation, Decide decide)
    {
        internal PluginGeneration Generation { get; } = generation;
        internal string Operation { get; } = operation;
        internal Decide Invoke { get; } = decide;
        internal bool Active { get; set; }
    }

    private readonly nint token;
    private readonly delegate* unmanaged[Cdecl]<nint, ulong, uint, int, byte*, int,
        delegate* unmanaged[Cdecl]<nint, ulong, void*, float*, int>, int> register;
    private readonly Dictionary<ulong, Registration> registrations = [];
    private ulong next;

    internal GamePolicyRegistry(nint token, nint registrar)
    {
        this.token = token;
        register = (delegate* unmanaged[Cdecl]<nint, ulong, uint, int, byte*, int,
            delegate* unmanaged[Cdecl]<nint, ulong, void*, float*, int>, int>)registrar;
    }

    internal void Enable(PluginGeneration owner, Plugin plugin)
    {
        plugin.Patches.Damage.Register = patch => Add(owner, (uint)patch.Kind, patch.Order, patch.Id, (input, output) =>
        {
            if (input == null || output == null) return -1;
            var value = *(DamageInput*)input;
            var result = patch.Handler(new DamageArguments(value.Amount, value.Multiplier), value.Current);
            *output = result.Amount;
            return result.SkipOriginal ? 1 : 0;
        });
        plugin.Patches.Medkit.Register = policy => Add(owner, MedkitActivationKind, 0, "", (input, _) =>
        {
            if (input == null) return -1;
            var value = *(MedkitInput*)input;
            return policy(new MedkitActivation(value.Connection, value.Incarnation, value.Serial, value.Heal, value.Flags == 1)) switch
            {
                MedkitDecision.UseVanilla => 0,
                MedkitDecision.SuppressVanillaPayload => 1,
                _ => -1,
            };
        });
        plugin.Patches.Medkit.RegisterStartAdmission = policy => Add(owner, MedkitStartKind, 0, "", (input, _) =>
        {
            if (input == null) return -1;
            using var phase = MedkitStartPolicyPhase.Enter();
            var value = *(MedkitInput*)input;
            return policy(new MedkitStartAdmission(value.Connection, value.Incarnation, value.Serial, checked((byte)value.Flags))) switch
            {
                MedkitStartDecision.UseVanilla => 0,
                MedkitStartDecision.DenyStart => 1,
                _ => -1,
            };
        });
        try { plugin.OnEnabled(); }
        finally
        {
            plugin.Patches.Damage.Register = null;
            plugin.Patches.Medkit.Register = null;
            plugin.Patches.Medkit.RegisterStartAdmission = null;
        }
    }

    private void Add(PluginGeneration owner, uint kind, int order, string name, Decide decide)
    {
        if (!ReferenceEquals(SlForgeNative.SubscriptionTag, owner))
            throw new InvalidOperationException("The policy requires the enabling generation.");
        ulong id = checked(++next);
        string operation = kind switch
        {
            MedkitActivationKind => "medkit_activation",
            MedkitStartKind => "medkit_start_admission",
            _ => "damage_patch",
        };
        registrations.Add(id, new Registration(owner, operation, decide));
        try
        {
            byte[] nameBytes = WireText.StrictUtf8.GetBytes(name);
            fixed (byte* bytes = nameBytes)
            {
                int status = register(token, id, kind, order, bytes, nameBytes.Length, &Dispatch);
                if (status != 0)
                    throw new InvalidOperationException($"Gameplay policy registration was rejected ({status}).");
            }
        }
        catch
        {
            registrations.Remove(id);
            throw;
        }
    }

    internal void SetActive(PluginGeneration owner, bool active)
    {
        foreach (Registration item in registrations.Values)
            if (ReferenceEquals(item.Generation, owner)) item.Active = active;
    }

    internal void Retire(PluginGeneration owner)
    {
        foreach (var row in registrations.Where(row => ReferenceEquals(row.Value.Generation, owner)).ToArray())
        {
            int status = register(token, row.Key, 0, 0, null, 0, null);
            if (status != 0) throw new InvalidOperationException($"Gameplay policy retirement was rejected ({status}).");
            registrations.Remove(row.Key);
        }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int Dispatch(nint ownerToken, ulong id, void* input, float* output)
    {
        try
        {
            if (!ManagedEventOwner.TryEnter(ownerToken, out var owner)) return -1;
            try
            {
                if (owner.Policies is not { } target ||
                    !target.registrations.TryGetValue(id, out var row) || !row.Active) return -1;
                object? prior = SlForgeNative.SubscriptionTag;
                long started = System.Diagnostics.Stopwatch.GetTimestamp();
                SlForgeNative.SubscriptionTag = row.Generation;
                try { return row.Invoke(input, output); }
                finally
                {
                    SlForgeNative.SubscriptionTag = prior;
                    owner.RecordPolicyCost(row.Generation.Id, row.Operation, started);
                }
            }
            finally { owner.Exit(); }
        }
        catch (Exception error)
        {
            GameIngress.LogError("gameplay policy dispatch", error);
            return -1;
        }
    }
}
