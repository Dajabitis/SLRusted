using SLForge.SDK.Plugin;

namespace SLForge.SDK.Events;

/// <summary>The handlers of one plugin.</summary>
internal sealed class PluginPermissionNews
{
    private readonly EventChannel<PermissionsChangedEvent> channel;
    private readonly Action<Exception> onError;

    internal PluginPermissionNews(Func<Action, EventChannel<PermissionsChangedEvent>> create, Action<Exception> onError)
    {
        this.onError = onError;
        channel = create(() => PermissionHub.Changed(this));
    }

    internal bool IsUsed => channel.HasSubscribers;
    internal IDisposable Subscribe(Action<PermissionsChangedEvent> handler, int priority) => channel.Subscribe(handler, priority);
    internal void Tell(PermissionsChangedEvent news) => channel.Dispatch(news, onError);
}

/// <summary>Tells plugins what has changed in the permissions, as long as one of them wants to know.</summary>
internal static class PermissionHub
{
    private const long LookEveryMilliseconds = 250;

    private static readonly object gate = new();
    private static volatile PluginPermissionNews[] plugins = [];
    private static ulong? told;
    private static long looked;

    internal static bool NeedsTurn => plugins.Length != 0 && System.Environment.TickCount64 - looked >= LookEveryMilliseconds;

    internal static void Changed(PluginPermissionNews plugin)
    {
        lock (gate)
        {
            bool isKnown = plugins.Contains(plugin);
            if (plugin.IsUsed && !isKnown)
            {
                // What was before the first handler is no news.
                if (plugins.Length == 0) told = null;
                plugins = [.. plugins, plugin];
            }
            else if (!plugin.IsUsed && isKnown) plugins = [.. plugins.Where(known => known != plugin)];
        }
    }

    /// <summary>A few times a second, while the game can be used.</summary>
    internal static void Turn()
    {
        looked = System.Environment.TickCount64;
        if (!SlForgeGame.HasGameplayApiV1) return;
        News[] news = PermissionRequest.Ask<News[]>(new { op = "changes", after = told ?? 0 }) ?? [];
        bool isFirst = told is null;
        told = news.Length != 0 ? news[^1].Revision : told ?? 0;
        if (isFirst) return;
        foreach (News one in news)
            foreach (PluginPermissionNews plugin in plugins) plugin.Tell(new(one.User, one.Rank, one.Text));
    }

    private sealed record News(ulong Revision, string? User, string? Rank, string Text);
}
