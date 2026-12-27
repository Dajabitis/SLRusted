extern alias sdk;
using LabApi.Events.Arguments.PlayerEvents;
using LabApi.Events.Handlers;
using LabApi.Features;
using LabApi.Features.Wrappers;
using Mirror;
using sdk::SLForge.SDK.Events;
using ConnectionState = sdk::SLForge.SDK.World.ConnectionState;
using SdkServer = sdk::SLForge.SDK.World.Server;

namespace SLForge.LabApi;

/// <summary>
/// Raises <see cref="PlayerEvents.Authenticating"/>, and keeps <see cref="NetworkServer.connections"/> up to date.
/// The server only holds newcomers while a plugin has asked for them.
/// </summary>
internal sealed class Newcomers(IPluginEvents events)
{
    private const string Failed = "Authentication failed.";

    private readonly Dictionary<int, PlayerAuthenticatingEventArgs> _waiting = [];
    private IDisposable? _subscription;

    /// <summary>Once a frame. Someone who is inside for long is only looked at now and then.</summary>
    public void Update(bool lookAtAll)
    {
        if (PlayerEvents.Authenticating.IsUsed)
            _subscription ??= events.Player.Authenticating(Ask);
        else
            Stop();

        foreach (NetworkConnectionToClient connection in NetworkServer.connections.Values.ToArray())
        {
            if (connection.isReady && !lookAtAll)
                continue;
            ConnectionState state = SdkServer.GetConnectionState(connection.connectionId);
            connection.isReady = state == ConnectionState.Ready;
            if (state != ConnectionState.Waiting)
                _waiting.Remove(connection.connectionId);
            if (state == ConnectionState.Gone)
                NetworkServer.connections.Remove(connection.connectionId);
        }
    }

    public void Start()
    {
        NetworkConnection.Closing = Close;
        Player.Entering = () => _waiting.Values.Count(args => args is { IsEntering: true, IsRejected: false }
            && SdkServer.GetConnectionState(args.Connection.connectionId) == ConnectionState.Waiting);
    }

    public void Stop()
    {
        _subscription?.Dispose();
        _subscription = null;
    }

    private void Ask(PlayerAuthenticatingEvent newcomer)
    {
        // The number may have been that of someone who is gone.
        NetworkServer.connections.Remove(newcomer.ConnectionId);
        NetworkConnectionToClient connection = NetworkServer.Of(newcomer.ConnectionId);
        connection.address = newcomer.IpAddress;
        PlayerAuthenticatingEventArgs args = new(connection, newcomer);
        _waiting[newcomer.ConnectionId] = args;
        IDisposable hold = newcomer.Hold();
        MainThread.Start(() => _ = AskAll(args, hold));
    }

    private static async Task AskAll(PlayerAuthenticatingEventArgs args, IDisposable hold)
    {
        // Named in the console already. Nobody gets in past a plugin that could not decide.
        try { await PlayerEvents.Authenticating.InvokeAsync(args); }
        catch (Exception) { args.Reject(Failed); }
        finally
        {
            args.IsEntering = true;
            hold.Dispose();
        }
    }

    private void Close(NetworkConnection connection)
    {
        if (_waiting.TryGetValue(connection.connectionId, out PlayerAuthenticatingEventArgs? args))
            args.Reject(string.Empty);
        else
            ServerTurn.Do(() => SdkServer.TryDisconnect(connection.connectionId, string.Empty));
    }
}
