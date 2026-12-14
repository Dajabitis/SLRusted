using System;
using System.IO;
using SLForge.SDK;
using SLForge.SDK.Exceptions;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Effects;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Features.Roles;
using SLForge.SDK.Native;
using SLForge.SDK.Plugin;
using SLForge.SDK.World;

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
        if (!Cassie.TryGetPendingCount(out var pendingBefore) ||
            !Cassie.TryEnqueue("HELLO FROM ROUNDTRIP") ||
            !Cassie.TryGetPendingCount(out var pendingAfter) || pendingAfter != pendingBefore + 1 ||
            !Cassie.TryClear() || !Cassie.TryGetPendingCount(out var pendingCleared) || pendingCleared != 0)
            throw new InvalidOperationException("Cassie queue round trip mismatch");
        if (!player.Movement.TrySetScale(new(2, 3, 4)) ||
            !player.Movement.TryGetScale(out var readScale) || readScale != new System.Numerics.Vector3(2, 3, 4) ||
            !player.Movement.TrySetScale(new(1, 1, 1)) ||
            !player.TrySetAdminFlag(AdminFlag.GodMode, true) ||
            !player.TryGetAdminFlags(out var adminFlags) || !adminFlags.HasFlag(AdminFlag.GodMode) ||
            !player.TrySetAdminFlag(AdminFlag.GodMode, false) ||
            !player.TrySetMuteFlags(VoiceMuteFlags.GlobalRegular) ||
            !player.TryGetMuteFlags(out var muteFlags) || muteFlags != VoiceMuteFlags.GlobalRegular ||
            !player.TrySetMuteFlags(VoiceMuteFlags.None))
            throw new InvalidOperationException("Readback round trip mismatch");
        if (Warhead.TryRead(out var warhead))
        {
            bool originalLocked = warhead.IsLocked;
            if (!Warhead.TrySetLocked(!originalLocked) ||
                !Warhead.TryRead(out var flipped) || flipped.IsLocked != !originalLocked ||
                !Warhead.TrySetLocked(originalLocked))
                throw new InvalidOperationException("Warhead lock flip mismatch");
        }
        if (Intercom.TryGetState(out var intercomBefore))
        {
            if (!Intercom.TrySetState(IntercomState.Cooldown) ||
                !Intercom.TryGetState(out var intercomAfter) || intercomAfter != IntercomState.Cooldown ||
                !Intercom.TrySetState(intercomBefore))
                throw new InvalidOperationException("Intercom state round trip mismatch");
        }
        Directory.CreateDirectory(DataDirectory!);
        File.AppendAllText(Path.Combine(DataDirectory!, "verified"), "verified");
    }
}
