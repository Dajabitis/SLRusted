namespace SLForge.SDK.Events;

/// <summary>
/// Someone who has connected and is about to get in. Nobody else sees them yet. They get in when every handler has
/// run and nothing from <see cref="Hold"/> is left, or are turned away with <see cref="Reject"/>. It may be used
/// from any thread, also after the handler; what it does happens within the next tick.
/// </summary>
public sealed class PlayerAuthenticatingEvent
{
    private readonly Newcomer newcomer;
    private readonly PluginNewcomers plugin;

    internal PlayerAuthenticatingEvent(Newcomer newcomer, PluginNewcomers plugin) =>
        (this.newcomer, this.plugin) = (newcomer, plugin);

    public int ConnectionId => newcomer.ConnectionId;
    /// <summary>Empty when the server is in offline mode.</summary>
    public string UserId => newcomer.UserId;
    /// <summary>Personal data: keep it out of logs.</summary>
    public string IpAddress => newcomer.IpAddress;

    /// <summary>Cancelled when they leave before they got in.</summary>
    public CancellationToken Left => newcomer.Left;
    public bool IsRejected => newcomer.Rejection is not null;
    public string? RejectionReason => newcomer.Rejection;

    /// <summary>Makes them wait until this is disposed. It ends by itself when the plugin is unloaded.</summary>
    public IDisposable Hold() => plugin.Hold(newcomer);

    /// <summary>Turns them away. This cannot be taken back.</summary>
    public void Reject(string reason)
    {
        ArgumentNullException.ThrowIfNull(reason);
        newcomer.Reject(reason);
    }

    /// <summary>Shows a text in the middle of their screen, instead of the one before. Rich text works.</summary>
    public void ShowMessage(string text)
    {
        ArgumentException.ThrowIfNullOrEmpty(text);
        newcomer.Show(text);
    }

    public void ClearMessage() => newcomer.Show(null);
}
