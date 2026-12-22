using System;
using System.IO;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

public sealed class GeneratorRouteWitness : Plugin
{
    private string? trace;

    public override void OnEnabled()
    {
        trace = Environment.GetEnvironmentVariable("SLFORGE_GENERATOR_NAMED_LOG")
            ?? throw new InvalidOperationException("Missing generator witness trace.");
        Write("enable");
        Events.Facility.GeneratorStarted(e => Observe(35, e.GeneratorNetId, e.IncarnationIdentity, e.ColliderId));
        Events.Facility.GeneratorEngaged(e => Observe(36, e.GeneratorNetId, e.ActorIdentity));
        Events.Facility.GeneratorUnlocked(e => Observe(57, e.GeneratorNetId, e.IncarnationIdentity));
        Events.Facility.GeneratorDoorToggled(e => Observe(58, e.GeneratorNetId, e.IncarnationIdentity, flag: e.Opened));
        Events.Facility.GeneratorActivationStopped(e => Observe(59, e.GeneratorNetId, e.IncarnationIdentity, flag: e.ViaCancelButton));
    }

    public override void OnDisabled() => Write("disable");

    private void Observe(int route, uint target, PlayerIncarnationIdentity? actor, int? collider = null, bool? flag = null)
    {
        string identity = actor is { } value
            ? $"{value.ConnectionId},{value.NetId},{value.PlayerId},{value.Incarnation}"
            : "-";
        Write($"typed;{route};{target};{identity};{collider?.ToString() ?? "-"};{(flag is bool bit ? (bit ? "1" : "0") : "-")}");
    }

    private void Write(string row) => File.AppendAllText(trace!, row + "\n");
}
