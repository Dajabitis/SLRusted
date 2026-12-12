using System;
using System.IO;
using SLForge.SDK;

/// Exercises the generated player and gameplay tables from an ordinary managed plugin.
public sealed class RoundTrip : Plugin
{
    private int roleChanges;

    public override void OnEnabled()
    {
        Commands.Register("roundtrip-hello", ctx => $"hello {string.Join(" ", ctx.Args)}");
        _ = RunOnServerAsync(Verify);
    }
    public override void OnDisabled() { }

    public override void OnRoleChanged(RoleChangedEvent change)
    {
        if (change.ConnectionId == 1 && change.NewRole == RoleTypeId.Scientist)
            roleChanges++;
    }

    private void Verify()
    {
        var player = Player.GetByConnectionId(1);
        if (!player.TrySetRole(RoleTypeId.Scientist, RoleSpawnFlags.None) ||
            player.Role.Type != RoleTypeId.Scientist || roleChanges != 1)
            throw new InvalidOperationException("Role event or committed role mismatch");
        player.SetHealth(73);
        if (player.Health != 73 || player.ReadState().Health != 73)
            throw new InvalidOperationException("Inconsistent health after owner command");
        Directory.CreateDirectory(DataDirectory!);
        File.AppendAllText(Path.Combine(DataDirectory!, "verified"), "verified");
    }
}
