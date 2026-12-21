using SLForge.SDK.Plugin;

public sealed class StockWaitingForPlayersProbe : Plugin
{
    public override void OnEnabled()
    {
        _ = Events.RoundRestarted(_ => Record("restart"));
        _ = Events.WaitingForPlayersEntered(value =>
            Record(FormattableString.Invariant($"lobby\t{value.SceneId}")));
    }

    public override void OnDisabled() { }

    private void Record(string line)
    {
        var data = DataDirectory ?? throw new InvalidOperationException("Missing scoped probe data.");
        Directory.CreateDirectory(data);
        File.AppendAllText(Path.Combine(data, "sync.tsv"), line + "\n");
    }
}
