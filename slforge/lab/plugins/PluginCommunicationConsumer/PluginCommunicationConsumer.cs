using SLForge.Lab.Contracts;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

namespace SLForge.Lab.PluginCommunicationConsumer;

/// <summary>
/// Extra lab participant (not one of the ten required names) that consumes the
/// ILabBus service. Its manifest must declare lab.plugin-communication as a
/// dependency; without that declaration the host refuses the service lookup.
/// </summary>
public sealed class PluginCommunicationConsumer : Plugin
{
    private ILabBus? bus;
    private int observed;

    public override void OnEnabled()
    {
        try
        {
            bus = Context.Services.Get<ILabBus>();
            Log.Info("lab.plugin-communication-consumer resolved ILabBus from its dependency.");
        }
        catch (Exception error)
        {
            bus = null;
            Log.Error($"lab.plugin-communication-consumer could not resolve ILabBus: {error.GetType().Name}: {error.Message}");
        }

        Events.Player.Joined(OnJoined, priority: 100);
        Commands.RegisterPublic("lab-bus-consumer-read", OnRead);
        Commands.RegisterPublic("lab-bus-consumer-status", OnStatus);
    }

    public override void OnDisabled()
    {
        Log.Info($"lab.plugin-communication-consumer disabled; observed={observed}");
        bus = null;
    }

    private void OnJoined(PlayerJoinedEvent e)
    {
        ILabBus? current = bus;
        if (current is null || !current.TryGet("player.joined", out LabBusMessage message)) return;
        observed++;
        Log.Info($"lab.plugin-communication-consumer observed topic='{message.Topic}' sequence={message.Sequence}.");
    }

    private string OnRead(PluginCommandContext command)
    {
        if (command.Args.Count != 1 || string.IsNullOrWhiteSpace(command.Args[0]))
            return "usage: lab-bus-consumer-read <topic>";
        ILabBus? current = bus;
        if (current is null) return "ILabBus unavailable (provider disabled or dependency missing)";
        return current.TryGet(command.Args[0], out LabBusMessage message)
            ? $"consumer topic='{message.Topic}' sequence={message.Sequence} payload='{message.Payload}'"
            : $"consumer: no message for topic '{command.Args[0]}'";
    }

    private string OnStatus(PluginCommandContext command)
        => $"lab.plugin-communication-consumer available={bus is not null} observed={observed}";
}
