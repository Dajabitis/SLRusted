namespace SLForge.SDK.Plugin;

public abstract partial class Plugin
{
    /// <summary>
    /// Queue a synchronous action for the player who issued a command using Named's live player API.
    /// This helper does not resolve a live player on Greenfield. There, queue the command and use
    /// <see cref="PluginCommandContext.TryGetScopedSenderIdentity"/> for a copied identity.
    /// Returns false for non-player or incomplete senders, cancellation or rejected queue admission.
    /// A true result means queued, not delivered: the next owner drain skips stale lives
    /// and reused connections. Unloading the plugin generation drops pending work.
    /// Permission checks remain at command registration/dispatch, not here.
    /// </summary>
    protected bool TryPostForSender(PluginCommandContext command, Action<Player> action,
        CancellationToken cancellation = default)
    {
        ArgumentNullException.ThrowIfNull(command);
        ArgumentNullException.ThrowIfNull(action);
        if (command.SenderKind is not (CommandSenderKind.RemoteAdmin or CommandSenderKind.ClientConsole)
            || command.ConnectionId is not >= 0
            || command.IncarnationIdentity is not { HasIncarnation: true } sender)
            return false;

        // Capture the value identity, not the argument list or a live Player.
        return TryPostToOwner(() =>
        {
            if (sender.TryResolve(out var player)) action(player);
        }, cancellation);
    }
}
