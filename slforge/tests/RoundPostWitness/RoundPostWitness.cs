using System;
using System.Buffers.Binary;
using System.IO;
using System.Numerics;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Plugin;
using Component = SLForge.SDK.World.Component;
using SceneObject = SLForge.SDK.World.SceneObject;

public class RoundPostWitness : Plugin
{
    private string? file;
    private int owner;

    protected virtual bool ObserveRoundRestarted => true;

    public override void OnEnabled()
    {
        file = Environment.GetEnvironmentVariable("SLFORGE_ROUND_POST_LOG")
            ?? throw new InvalidOperationException("Missing witness path.");
        owner = Environment.CurrentManagedThreadId;
        Events.Server.RoundStarted(v => Append($"typed;29;{v.PlayersSpawned}"));
        Events.Server.RoundEnded(v => Append($"typed;30;{(int)v.Winner}"));
        if (ObserveRoundRestarted)
        {
            Events.Server.RoundRestarted(_ => Append("typed;63;-"));
        }
        Append("enable");
    }

    public override void OnDisabled() => Append("disable");

    protected void Append(string record)
    {
        if (Environment.CurrentManagedThreadId != owner) throw new InvalidOperationException("Wrong owner thread.");
        File.AppendAllText(file!, record + "\n");
    }
}

public sealed class RoundRestartIdleWitness : RoundPostWitness
{
    protected override bool ObserveRoundRestarted => false;
}

public sealed class RoundRequestWitness : RoundPostWitness
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        Events.Server.RoundRestartRequested(v => Append($"typed;62;{(v.Automatic ? 1 : 0)}"));
    }
}

public sealed class CapabilityRetirementWitness : RoundPostWitness
{
    public override void OnEnabled()
    {
        base.OnEnabled();
        byte[] counter = SlForgeNative.Invoke("slforge.example.counter", 1, "get", []);
        Append($"native-service;{BinaryPrimitives.ReadInt64LittleEndian(counter)}");
        Context.Services.Register(new WitnessService());
        Patches.Damage.Replace("witness.local.damage", args => args.Amount * 2);
        Patches.Medkit.OnActivation(_ => MedkitDecision.SuppressVanillaPayload);
        Patches.Medkit.OnStartAdmission(_ =>
        {
            try { SlForgeNative.Invoke("slforge.example.counter", 1, "get", []); }
            catch (ServiceCallException error) when (error.Code == "native_error")
            {
                return MedkitStartDecision.DenyStart;
            }
            throw new InvalidOperationException("The Medkit start policy could call native services.");
        });
        OnServerReady(ExerciseCapabilities);
    }

    private void ExerciseCapabilities()
    {
        byte[] response = SlForgeNative.Invoke("witness.local.service", 1, "invoke", []);
        if (response.Length != 5000 || response[0] != 1)
            throw new InvalidOperationException("The response retry repeated the managed service call.");
        try { SlForgeNative.Invoke("witness.local.service", 1, "reject", []); }
        catch (ServiceCallException error) when (error.Code == "witness_error")
        {
            Append("managed-service");
        }
        SceneObject scene = SceneObject.Create("capability-witness");
        if (scene.Name != "capability-witness")
            throw new InvalidOperationException("The negotiated scene did not preserve the object.");
        scene.AddComponent<SceneWitness>().Destroyed = () => Append("scene-destroyed");
        Pickup pickup = Pickups.Spawn(ItemTypeId.Medkit, Vector3.Zero, Quaternion.Identity);
        if (!pickup.Exists) throw new InvalidOperationException("The spawned pickup is not live.");
        Append($"pickup;{pickup.NetId}");
    }

    public sealed class SceneWitness : Component
    {
        internal Action? Destroyed { get; set; }
        protected override void OnDestroy() => Destroyed?.Invoke();
    }

    private sealed class WitnessService : ISlForgeAbiService
    {
        private byte calls;
        public string ServiceId => "witness.local.service";
        public uint Version => 1;

        public byte[] Call(string method, ReadOnlySpan<byte> args)
        {
            if (method != "invoke") throw new ServiceCallException("witness_error", "Typed failure.");
            var result = new byte[5000];
            result[0] = ++calls;
            return result;
        }
    }
}
