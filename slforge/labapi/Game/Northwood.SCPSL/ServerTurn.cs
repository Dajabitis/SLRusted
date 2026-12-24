/// <summary>
/// Whether plugins may use the server right now. It asks about damage, deaths and effects in the middle
/// of them, when it cannot be used: plugins then see what was known last, and what they do waits.
/// </summary>
internal static class ServerTurn
{
    private static readonly Queue<Action> Waiting = [];
    private static int _questions;

    public static bool IsOpen => _questions == 0;

    /// <summary>Changes with every frame.</summary>
    public static int Frame { get; private set; }

    /// <summary>Set while something is carried out that plugins have been asked about already.</summary>
    public static bool IsSettled { get; private set; }

    /// <summary>Runs a plugin's answer to a question of the server.</summary>
    public static void Answer(Action answer)
    {
        _questions++;
        try { answer(); }
        finally { _questions--; }
    }

    /// <summary>Now, or as soon as the server can be used again.</summary>
    public static void Do(Action action)
    {
        if (IsOpen)
            action();
        else
            Waiting.Enqueue(action);
    }

    /// <summary>With the next frame, after what the server is doing now.</summary>
    public static void Later(Action action) => Waiting.Enqueue(action);

    /// <summary>As <see cref="Do"/>, without asking plugins about it.</summary>
    public static void DoSettled(Action action) => Do(() =>
    {
        IsSettled = true;
        try { action(); }
        finally { IsSettled = false; }
    });

    /// <summary>Does what has waited. One failure does not stop the rest.</summary>
    public static void Flush(Action<Exception> failed)
    {
        Frame++;
        // What these cause may add more, which waits for the next time.
        for (int left = Waiting.Count; left > 0; left--)
        {
            try { Waiting.Dequeue()(); }
            catch (Exception e) { failed(e); }
        }
    }

    public static void Forget() => Waiting.Clear();
}
