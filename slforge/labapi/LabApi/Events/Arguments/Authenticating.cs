extern alias sdk;
using LabApi.Features;
using Mirror;
using SdkAuthenticating = sdk::SLForge.SDK.Events.PlayerAuthenticatingEvent;

namespace LabApi.Events.Arguments.PlayerEvents;

/// <summary>Someone who has connected and waits until every handler is done. Nobody else sees them yet.</summary>
public sealed class PlayerAuthenticatingEventArgs : EventArgs, ILabAsyncEventArgs
{
    private readonly SdkAuthenticating _newcomer;

    internal PlayerAuthenticatingEventArgs(NetworkConnectionToClient connection, SdkAuthenticating newcomer) =>
        (Connection, _newcomer) = (connection, newcomer);

    public NetworkConnectionToClient Connection { get; }
    /// <summary>Cancelled when they leave.</summary>
    public CancellationToken CancellationToken => _newcomer.Left;
    public bool IsCancelled => CancellationToken.IsCancellationRequested;
    public bool IsCancellationRequested => IsCancelled;
    public bool IsRejected => _newcomer.IsRejected;
    public string RejectionReason => _newcomer.RejectionReason ?? string.Empty;
    public bool IsPropagationStopped => IsRejected;

    /// <summary>Whether the plugins let them go on: they take a slot, although the server does not count them yet.</summary>
    internal bool IsEntering { get; set; }

    /// <summary>The text is on its way with the next frame.</summary>
    public Task ShowMessageAsync(string message)
    {
        if (string.IsNullOrEmpty(message))
            return ClearMessageAsync();
        IsEntering = false;
        _newcomer.ShowMessage(message);
        return Task.CompletedTask;
    }

    public Task ClearMessageAsync()
    {
        // A plugin takes its text away when the wait is over.
        IsEntering = true;
        _newcomer.ClearMessage();
        return Task.CompletedTask;
    }

    public Task ExecuteOnMainThreadAsync(Action action) => MainThread.Run(action, CancellationToken);
    public Task ExecuteOnBackgroundThreadAsync(Action action) => Task.Run(action, CancellationToken);
    public Task ExecuteOnBackgroundThreadAsync(Func<Task> work) => Task.Run(work, CancellationToken);

    public void Reject(string reason) => _newcomer.Reject(reason ?? string.Empty);
}
