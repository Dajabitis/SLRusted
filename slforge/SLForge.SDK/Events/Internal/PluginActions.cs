namespace SLForge.SDK.Events;

/// <summary>The <see cref="ActionHooks{T}"/> of one plugin, made when it first asks for them.</summary>
internal sealed class PluginActions(Func<string, IActionChannels> channels, Action<Action> defer, Action<string, Exception>? report)
{
    private const int MaxUntold = 1024;

    /// <summary>What two events of one kind differ in: the action, and for some whether it goes on or off.</summary>
    private readonly record struct Key(DecisionKinds Kind, DecisionActions Action, bool? IsSet);

    private readonly object gate = new();
    private volatile Dictionary<Key, IActionRoute> routes = [];
    private readonly Queue<(IActionRoute Route, Question Question)> untold = new();
    private volatile int wanted;

    internal DecisionKinds Wanted => (DecisionKinds)wanted;

    internal ActionHooks<T> Of<T>(DecisionActions action, bool? isSet = null) where T : ActionEvent, new() =>
        Of<T>(action is DecisionActions.Voice or DecisionActions.VoiceHeard ? DecisionKinds.Voice : DecisionKinds.Action, action, isSet);

    internal ActionHooks<T> Of<T>(DecisionKinds kind, bool? isSet = null) where T : ActionEvent, new() =>
        Of<T>(kind, DecisionActions.None, isSet);

    private ActionHooks<T> Of<T>(DecisionKinds kind, DecisionActions action, bool? isSet) where T : ActionEvent, new()
    {
        Key key = new(kind, action, isSet);
        lock (gate)
        {
            if (routes.TryGetValue(key, out IActionRoute? known)) return (ActionHooks<T>)known;
            string name = action == DecisionActions.None ? $"{kind}" : $"{action}";
            IActionChannels own = channels(name);
            ActionHooks<T> hooks = new(own.Create<T>(Changed), own.Create<T>(Changed), error => report?.Invoke(name, error));
            routes = new(routes) { [key] = hooks };
            return hooks;
        }
    }

    private void Changed()
    {
        lock (gate)
        {
            wanted = (int)routes.Where(route => route.Value.HasSubscribers)
                .Aggregate(DecisionKinds.None, (kinds, route) => kinds | route.Key.Kind);
        }
        ActionHub.Changed(this);
    }

    private IEnumerable<IActionRoute> RoutesOf(Question question)
    {
        Dictionary<Key, IActionRoute> known = routes;
        if (known.TryGetValue(new(question.Kind, question.Action, null), out IActionRoute? route)) yield return route;
        if (known.TryGetValue(new(question.Kind, question.Action, question.Subject.IsSet), out route)) yield return route;
    }

    internal void Ask(Question question)
    {
        foreach (IActionRoute route in RoutesOf(question))
            route.Ask(question);
        // The server only asks about listeners when somebody wants it.
        if (question.Action == DecisionActions.Voice
            && routes.TryGetValue(new(DecisionKinds.Voice, DecisionActions.VoiceHeard, null), out IActionRoute? heard) && heard.HasSubscribers)
            question.Detail = 1;
    }

    /// <summary>Tells the plugin in its next turn, when the game can be used.</summary>
    internal void Tell(Question question)
    {
        foreach (IActionRoute route in RoutesOf(question))
        {
            if (!route.HasLateSubscribers) continue;
            // One turn for all that has happened, as a plugin only has room for a few.
            if (untold.Count == 0)
            {
                try { defer(TellAll); }
                catch (Exception error)
                {
                    report?.Invoke("After", error);
                    return;
                }
            }
            if (untold.Count == MaxUntold) untold.Dequeue();
            untold.Enqueue((route, question));
        }
    }

    private void TellAll()
    {
        // What the handlers cause gets a turn of its own.
        (IActionRoute Route, Question Question)[] now = [.. untold];
        untold.Clear();
        foreach ((IActionRoute route, Question question) in now)
            route.Tell(question);
    }
}

internal interface IActionChannels
{
    EventChannel<T> Create<T>(Action onChanged);
}
