namespace SLForge.SDK.Events;

/// <summary>Someone who waits to get in, and what plugins have said about them.</summary>
internal sealed class Newcomer(int connectionId, string userId, string ipAddress)
{
    private readonly object gate = new();
    private readonly CancellationTokenSource left = new();
    private int holds;
    private string? text;
    private bool isTextNew;

    internal int ConnectionId { get; } = connectionId;
    internal string UserId { get; } = userId;
    internal string IpAddress { get; } = ipAddress;
    internal CancellationToken Left => left.Token;
    internal string? Rejection { get; private set; }

    internal void Reject(string reason)
    {
        lock (gate) Rejection ??= reason;
    }

    /// <summary>For a handler that has failed.</summary>
    internal void RestoreRejection(string? before)
    {
        lock (gate) Rejection = before;
    }

    internal void Show(string? value)
    {
        lock (gate) (text, isTextNew) = (value, true);
    }

    internal void AddHold()
    {
        lock (gate) holds++;
    }

    internal void EndHold()
    {
        lock (gate) holds--;
    }

    /// <summary>Tells the server what has changed. True when it has the answer.</summary>
    internal bool Settle()
    {
        string? shown, rejection;
        bool isNew, isDone;
        lock (gate)
        {
            (shown, isNew, rejection) = (text, isTextNew, Rejection);
            isDone = rejection is not null || holds == 0;
            isTextNew = false;
        }
        if (isNew && !isDone) SlForgeGame.NewcomerPopup(ConnectionId, shown);
        if (isDone) SlForgeGame.NewcomerAnswer(ConnectionId, rejection);
        return isDone;
    }

    /// <summary>What plugins have hung on <see cref="Left"/> runs right now.</summary>
    internal void Leave() => left.Cancel();
}

/// <summary>The handlers of one plugin, and those it keeps waiting.</summary>
internal sealed class PluginNewcomers
{
    private readonly object gate = new();
    private readonly List<HoldToken> holds = [];
    private readonly EventChannel<PlayerAuthenticatingEvent> channel;
    private readonly Action<Exception> onError;

    internal PluginNewcomers(Func<Action, EventChannel<PlayerAuthenticatingEvent>> create, Action<Exception> onError)
    {
        this.onError = onError;
        channel = create(Changed);
    }

    internal bool IsUsed => channel.HasSubscribers;
    internal void Report(Exception error) => onError(error);

    internal IDisposable Subscribe(Action<PlayerAuthenticatingEvent> handler, int priority) => channel.Subscribe(handler, priority);

    private void Changed()
    {
        NewcomerHub.Changed(this);
        if (!IsUsed) EndHolds(0);
    }

    internal void Ask(Newcomer newcomer) =>
        channel.DispatchStaged(new(newcomer, this), _ => (Count(), newcomer.Rejection), (_, before) =>
        {
            EndHolds(before.Item1);
            newcomer.RestoreRejection(before.Rejection);
        }, onError);

    private int Count()
    {
        lock (gate) return holds.Count;
    }

    internal IDisposable Hold(Newcomer newcomer)
    {
        HoldToken token = new(this, newcomer);
        newcomer.AddHold();
        lock (gate) holds.Add(token);
        // One of a plugin that is gone would never end.
        if (!IsUsed) token.Dispose();
        return token;
    }

    private void EndHolds(int from)
    {
        HoldToken[] ending;
        lock (gate) ending = [.. holds.Skip(from)];
        foreach (HoldToken token in ending) token.Dispose();
    }

    private sealed class HoldToken(PluginNewcomers owner, Newcomer newcomer) : IDisposable
    {
        private int isDone;

        public void Dispose()
        {
            if (Interlocked.Exchange(ref isDone, 1) != 0) return;
            lock (owner.gate) owner.holds.Remove(this);
            newcomer.EndHold();
        }
    }
}

/// <summary>Asks the plugins about everybody who connects, as long as one of them wants to know.</summary>
internal static class NewcomerHub
{
    private static readonly object gate = new();
    private static volatile PluginNewcomers[] plugins = [];
    private static readonly List<Newcomer> waiting = [];
    private static bool isListening;

    internal static bool NeedsTurn => plugins.Length != 0 || isListening;

    internal static void Changed(PluginNewcomers plugin)
    {
        lock (gate)
        {
            bool isKnown = plugins.Contains(plugin);
            if (plugin.IsUsed && !isKnown) plugins = [.. plugins, plugin];
            else if (!plugin.IsUsed && isKnown) plugins = [.. plugins.Where(known => known != plugin)];
        }
    }

    /// <summary>Once a tick, while the game can be used.</summary>
    internal static void Turn()
    {
        if (!SlForgeGame.HasGameplayApiV1) return;
        PluginNewcomers[] asked = plugins;
        // Said every time, as the server lets everybody in when it hears nothing for long.
        if (asked.Length != 0)
        {
            SlForgeGame.NewcomersListen(true);
            isListening = true;
        }
        while (SlForgeGame.NewcomerNext(out Newcomer? newcomer))
        {
            // The server may use the number of someone who has left again.
            Forget(known => known.ConnectionId == newcomer.ConnectionId, asked);
            waiting.Add(newcomer);
            foreach (PluginNewcomers plugin in asked) plugin.Ask(newcomer);
        }
        Forget(known => SlForgeGame.StateOfConnection(known.ConnectionId) != ConnectionState.Waiting, asked);
        waiting.RemoveAll(newcomer => newcomer.Settle());
        if (asked.Length != 0 || !isListening) return;
        SlForgeGame.NewcomersListen(false);
        isListening = false;
    }

    private static void Forget(Predicate<Newcomer> isGone, PluginNewcomers[] asked)
    {
        foreach (Newcomer gone in waiting.FindAll(isGone))
        {
            waiting.Remove(gone);
            try { gone.Leave(); }
            catch (Exception error)
            {
                if (asked.Length != 0) asked[0].Report(error);
            }
        }
    }
}
