using System;
using System.IO;
using SLForge.SDK.Plugin;

public class StockWaitingForPlayersProbe : Plugin
{
    public override void OnEnabled()
    {
        _ = Events.Server.RoundRestarted(_ => Record("restart"));
        if (ObserveLobby)
            _ = Events.Server.WaitingForPlayersEntered(value =>
                Record(FormattableString.Invariant($"lobby\t{value.SceneId}")));
        Record("enable");
    }

    protected virtual bool ObserveLobby => true;

    public override void OnDisabled() => Record("disable");

    private void Record(string line)
    {
        var data = DataDirectory ?? throw new InvalidOperationException("Missing scoped probe data.");
        Directory.CreateDirectory(data);
        File.AppendAllText(Path.Combine(data, "sync.tsv"), line + "\n");
    }
}

public sealed class StockLobbyIdleProbe : StockWaitingForPlayersProbe
{
    protected override bool ObserveLobby => false;
}
