namespace SLForge.Lab.Contracts;

/// <summary>
/// One published lab message. A lab-only, transport-free contract: the provider
/// stores the latest message per topic so a consumer can read it on a later
/// owner-thread callback. Values are immutable copies, never live game objects.
/// </summary>
public sealed record LabBusMessage(string Topic, string Payload, long Sequence, DateTimeOffset PublishedAt);

/// <summary>
/// Public lab contract used by the PluginCommunication provider and by a
/// dependent lab consumer. It is registered through
/// <c>IModuleContext.Services.Register&lt;ILabBus&gt;</c> during OnEnabled and
/// resolved by a plugin whose manifest declares the provider as a dependency.
/// </summary>
public interface ILabBus
{
    /// <summary>Publish the latest payload for a bounded, non-empty topic.</summary>
    void Publish(string topic, string payload);

    /// <summary>Read the latest message for a topic without consuming it.</summary>
    bool TryGet(string topic, out LabBusMessage message);

    /// <summary>Snapshot of topics currently holding a message.</summary>
    IReadOnlyList<string> Topics { get; }

    /// <summary>Total successful publishes in this provider generation.</summary>
    long PublishedCount { get; }
}
