using System.Globalization;
using SLForge.SDK.Exceptions;
using SLForge.SDK.Plugin;

public sealed class ScopedReadWitness : Plugin
{
    public override void OnEnabled()
    {
        if (!Context.GameReads.HasMap || !Context.GameReads.HasPlayerRoster)
            throw new InvalidOperationException("The private Services slice did not advertise both capabilities.");
        try
        {
            _ = Context.GameReads.ReadPlayerRoster();
            throw new InvalidOperationException("Activation incorrectly supplied a published game read.");
        }
        catch (GameApiUnavailableException error) when (error.Reason == GameApiUnavailableReason.ContextRejected) { }
        if (!TryPostToOwner(Capture))
            throw new InvalidOperationException("Scoped read acceptance was not queued.");
    }

    private void Capture()
    {
        var roster = Context.GameReads.ReadPlayerRoster();
        var map = Context.GameReads.CaptureMap();
        var host = roster.Single(p => p.Handle.Id == 0);
        var joined = roster.Single(p => p.Handle.Id == 1);
        var pickup = map.Pickups.Single();
        var door = map.Doors.First(d => map.TryGetRoom(d, out _));
        if (!map.TryGetRoom(door, out var room) || !map.GetDoors(room).Contains(door))
            throw new InvalidOperationException("Actual captured room/door join was not reciprocal.");
        string record = string.Create(CultureInfo.InvariantCulture,
            $"{host.Handle.Generation},{host.NetId},{host.PlayerId},{joined.Handle.Generation},{joined.NetId},{joined.PlayerId},{room.WorldId},{map.Rooms.Count},{door.NetId},{door.Handle.Generation},{door.ComponentIndex},{pickup.NetId},{pickup.Handle.Generation},{pickup.Serial}");
        string root = DataDirectory ?? throw new InvalidOperationException("No isolated data directory.");
        Directory.CreateDirectory(root);
        using var file = new StreamWriter(new FileStream(Path.Combine(root, "scope.txt"), FileMode.CreateNew));
        file.WriteLine(record);
    }

    public override void OnDisabled() { }
}
