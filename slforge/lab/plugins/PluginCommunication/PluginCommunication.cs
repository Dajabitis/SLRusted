using SLForge.Lab.Contracts;
using SLForge.SDK.Events;
using SLForge.SDK.Plugin;

namespace SLForge.Lab.PluginCommunication;

/// <summary>
/// In-memory provider for the lab's public ILabBus contract. The service is
/// registered during OnEnabled and is visible only to plugins that declare this
/// plugin in their manifest dependencies and resolve it from IServiceAccess.
/// Message values are copies; no live game object escapes the callback.
/// </summary>
public sealed class PluginCommunication : Plugin
{
    private LabBus? bus;

    public override void OnEnabled()
    {
        bus = new LabBus();
        Context.Services.Register<ILabBus>(bus);
        Events.Player.Joined(OnJoined, priority: 0);
        Commands.RegisterAdmin("lab-bus-publish", AdminPermission.ServerConsoleCommands, OnPublish);
        Commands.RegisterPublic("lab-bus-read", OnRead);
        Commands.RegisterPublic("lab-bus-status", OnStatus);
        Log.Info("lab.plugin-communication enabled; ILabBus registered through IServiceAccess");
    }

    public override void OnDisabled()
    {
        Log.Info($"lab.plugin-communication disabled; publishes={bus?.PublishedCount ?? 0}");
        bus = null;
        // The host retires the IServiceAccess scope; no public unregister API exists.
    }

    private void OnJoined(PlayerJoinedEvent e)
        => TryPublish("player.joined", e.Player.Nickname);

    private string OnPublish(PluginCommandContext command)
    {
        if (command.Args.Count < 2)
            return "usage: lab-bus-publish <topic> <payload...>";
        string topic = command.Args[0];
        string payload = string.Join(' ', command.Args.Skip(1));
        return TryPublish(topic, payload)
            ? $"lab-bus-publish ok topic='{topic}' sequence={bus?.PublishedCount ?? 0}"
            : "lab-bus-publish rejected: topic or payload is invalid";
    }

    private bool TryPublish(string topic, string payload)
    {
        LabBus? current = bus;
        if (current is null) return false;
        try
        {
            current.Publish(topic, payload);
            return true;
        }
        catch (ArgumentException error)
        {
            Log.Warn($"lab.plugin-communication publish rejected: {error.Message}");
            return false;
        }
    }

    private string OnRead(PluginCommandContext command)
    {
        if (command.Args.Count != 1 || string.IsNullOrWhiteSpace(command.Args[0]))
            return "usage: lab-bus-read <topic>";
        LabBus? current = bus;
        if (current is null) return "bus unavailable";
        return current.TryGet(command.Args[0], out LabBusMessage message)
            ? $"topic='{message.Topic}' sequence={message.Sequence} at={message.PublishedAt:O} payload='{message.Payload}'"
            : $"no message for topic '{command.Args[0]}'";
    }

    private string OnStatus(PluginCommandContext command)
    {
        LabBus? current = bus;
        return current is null
            ? "lab.plugin-communication bus unavailable"
            : $"lab.plugin-communication topics={string.Join(',', current.Topics)} publishes={current.PublishedCount}";
    }

    private sealed class LabBus : ILabBus
    {
        private readonly object gate = new();
        private readonly Dictionary<string, LabBusMessage> latest = new(StringComparer.Ordinal);
        private long sequence;

        public IReadOnlyList<string> Topics
        {
            get
            {
                lock (gate) return [.. latest.Keys];
            }
        }

        public long PublishedCount => Interlocked.Read(ref sequence);

        public void Publish(string topic, string payload)
        {
            ArgumentNullException.ThrowIfNull(topic);
            ArgumentNullException.ThrowIfNull(payload);
            if (topic.Length is < 1 or > 64 || !topic.All(static c => char.IsAsciiLetterOrDigit(c) || c is '.' or '_' or '-'))
                throw new ArgumentException("Topic must be 1-64 ASCII letters, digits, '.', '_' or '-'.", nameof(topic));
            if (payload.Length > 512)
                throw new ArgumentException("Payload must be at most 512 characters.", nameof(payload));

            long next = Interlocked.Increment(ref sequence);
            var message = new LabBusMessage(topic, payload, next, DateTimeOffset.UtcNow);
            lock (gate) latest[topic] = message;
        }

        public bool TryGet(string topic, out LabBusMessage message)
        {
            lock (gate) return latest.TryGetValue(topic, out message!);
        }
    }
}
