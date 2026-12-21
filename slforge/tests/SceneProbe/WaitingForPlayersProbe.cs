using SLForge.SDK.Plugin;

public sealed class WaitingForPlayersProbe : Plugin
{
    public override void OnEnabled()
    {
        // Deliberately rely on the framework's subscription cleanup on unload.
        _ = Events.Server.WaitingForPlayersEntered(value =>
        {
            if (!TryPostToOwner(() => Record(value.SceneId)))
                throw new InvalidOperationException("The lobby probe could not post owner work.");
        });
    }

    public override void OnDisabled() { }

    void Record(ulong sceneId)
    {
        var data = DataDirectory ?? throw new InvalidOperationException("Missing scoped probe data.");
        Directory.CreateDirectory(data);
        File.AppendAllText(Path.Combine(data, "lobby.tsv"),
            FormattableString.Invariant($"scene\t{sceneId}\n"));
    }
}
