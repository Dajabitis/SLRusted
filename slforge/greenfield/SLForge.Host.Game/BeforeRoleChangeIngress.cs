using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.SDK.Features.Roles;

namespace SLForge.Greenfield.Game;

// Local candidate until the common wire shape/slot is reserved. The Native side owns all borrows.
[StructLayout(LayoutKind.Sequential)]
internal struct BeforeRoleChangeProposal
{
    internal int NewRole;
    internal uint SpawnFlags;
    internal int Cancelled;
}

public static unsafe partial class GameIngress
{
    private static readonly UTF8Encoding StrictBeforeRoleChangeUtf8 = new(false, true);
    private const int MaxRoleChangeReasonBytes = 4096;

    // Actor and reason are immutable, non-overlapping synchronous borrows; only the
    // separate proposal is written on Ok. Never enter the native owner-command scope.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int BeforeRoleChange(nint token, PlayerIdentityV1* actor, int previousRole,
        byte* reason, int reasonBytes, BeforeRoleChangeProposal* proposal)
    {
        if (actor == null || proposal == null || previousRole is < sbyte.MinValue or > sbyte.MaxValue ||
            reasonBytes is < 0 or > MaxRoleChangeReasonBytes || (reasonBytes != 0 && reason == null))
            return (int)DecisionStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnterBeforeRoleChange(token, out var owner))
                return (int)DecisionStatus.HostError;
            BeforeRoleChangeProposal result;
            try
            {
                PlayerIdentityV1 identity = *actor;
                BeforeRoleChangeProposal seed = *proposal;
                // The native Session can supply a connection without an installed player handle.
                // Match Named's zero identity fields; these copied values never grant a live read.
                if (identity.ConnectionId < 0 || identity.Reserved != 0 ||
                    seed.NewRole is < sbyte.MinValue or > sbyte.MaxValue ||
                    seed.SpawnFlags > byte.MaxValue || seed.Cancelled is not (0 or 1))
                    return (int)DecisionStatus.InvalidInput;
                string changeReason = reasonBytes == 0 ? string.Empty
                    : StrictBeforeRoleChangeUtf8.GetString(new ReadOnlySpan<byte>(reason, reasonBytes));
                var snapshot = new RoleChangeSnapshot(identity, (RoleTypeId)previousRole, changeReason);
                result = owner.Notifications.DecideBeforeRoleChange(in snapshot, seed);
            }
            finally { owner.Exit(); }
            *proposal = result;
            return (int)DecisionStatus.Ok;
        }
        catch (DecoderFallbackException) { return (int)DecisionStatus.InvalidInput; }
        catch (Exception) { return (int)DecisionStatus.HostError; }
    }
}
