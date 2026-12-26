namespace SLForge.SDK.Events;

internal interface IActionRoute
{
    bool HasSubscribers { get; }
    bool HasLateSubscribers { get; }
    void Ask(Question question);
    void Tell(Question question);
}

/// <summary>One action of the game, with a chance to refuse or change it and to hear of it.</summary>
internal sealed class ActionHooks<T> : IActionRoute where T : ActionEvent, new()
{
    private readonly EventChannel<T> before;
    private readonly EventChannel<T> after;
    private readonly Action<Exception> onError;

    internal ActionHooks(EventChannel<T> before, EventChannel<T> after, Action<Exception> onError) =>
        (this.before, this.after, this.onError) = (before, after, onError);

    /// <summary>Runs before it happens. The server waits meanwhile, so answer quickly. What a handler that throws
    /// has changed does not count.</summary>
    internal IDisposable Before(Action<T> handler, int priority = 0) => before.Subscribe(handler, priority);

    /// <summary>Runs soon after no plugin has refused it, when the game can be used. The game may still have
    /// stopped it for a reason of its own.</summary>
    internal IDisposable After(Action<T> handler, int priority = 0) => after.Subscribe(handler, priority);

    bool IActionRoute.HasSubscribers => before.HasSubscribers || after.HasSubscribers;
    bool IActionRoute.HasLateSubscribers => after.HasSubscribers;

    void IActionRoute.Ask(Question question)
    {
        if (!before.HasSubscribers) return;
        T args = new();
        args.Bind(question, happened: false);
        before.DispatchStaged(args, _ => question.State, (_, state) => question.State = state, onError,
            (_, _) => question.State.IsValid);
    }

    void IActionRoute.Tell(Question question)
    {
        T args = new();
        args.Bind(question, happened: true);
        after.Publish(args);
    }
}
