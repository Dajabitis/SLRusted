using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using SLForge.Greenfield.Wire;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Features.Roles;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    private static readonly UTF8Encoding RoleReasonUtf8 = new(false, true);

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int RoleChangeCompleted(nint context, RoleChangedV1* input, byte* reason)
    {
        if (input == null) return (int)NotificationStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnter(context, out var owner)) return (int)NotificationStatus.HostError;
            try
            {
                if (!owner.PlayerOutcomePostEnabled) return (int)NotificationStatus.HostError;
                var row = *input;
                if (row.Actor.ConnectionId < 0 || row.Actor.Reserved != 0 ||
                    row.PreviousRole is < -128 or > 127 || row.NewRole is < -128 or > 127 ||
                    row.Flags > byte.MaxValue || row.ReasonBytes is < 0 or > 4096 ||
                    (row.ReasonBytes > 0 && reason == null))
                    return (int)NotificationStatus.InvalidInput;
                string copied = row.ReasonBytes == 0 ? string.Empty
                    : RoleReasonUtf8.GetString(new ReadOnlySpan<byte>(reason, row.ReasonBytes));
                owner.Notifications.RoleChanged(new RoleChangedEvent(row.Actor.ConnectionId, row.Actor.NetId,
                    row.Actor.PlayerId, (RoleTypeId)row.PreviousRole, (RoleTypeId)row.NewRole,
                    RoleSpawnFlagsWire.FromWireByte((byte)row.Flags), row.Actor.Incarnation, copied));
                return (int)NotificationStatus.Ok;
            }
            finally { owner.Exit(); }
        }
        catch (DecoderFallbackException) { return (int)NotificationStatus.InvalidInput; }
        catch (Exception) { return (int)NotificationStatus.HostError; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int PlayerDied(nint context, PlayerDiedV1* input) =>
        ScopedNotification(context, input, static owner => owner.PlayerOutcomePostEnabled, static (notifications, row) =>
        {
            if (row.Victim.ConnectionId < 0 || row.Victim.Reserved != 0 || row.Attacker.Reserved != 0 ||
                row.Reserved != 0 || row.HasAttacker is not (0 or 1) ||
                (row.HasAttacker == 1 && row.Attacker.ConnectionId < 0) || !double.IsFinite(row.Damage))
                return NotificationStatus.InvalidInput;
            notifications.PlayerDied(new PlayerDiedEvent(row.Victim.ConnectionId, row.Victim.NetId,
                row.Victim.PlayerId, row.Victim.Incarnation, row.HasAttacker != 0 ? row.Attacker.ConnectionId : null,
                (DamageKind)row.Kind, (DamageTranslation)row.Translation, row.Damage,
                row.Attacker.NetId, row.Attacker.PlayerId, row.Attacker.Incarnation));
            return NotificationStatus.Ok;
        });
}
