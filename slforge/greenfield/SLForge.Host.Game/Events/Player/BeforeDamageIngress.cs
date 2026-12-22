using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    // Both pointers are trusted, non-overlapping synchronous borrows. The immutable
    // request is copied; only the two proposal fields can change on an Ok result.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int BeforeDamage(nint token, BeforeDamageInput* input, BeforeDamageProposal* proposal)
    {
        if (input == null || proposal == null) return (int)DecisionStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnter(token, out var owner)) return (int)DecisionStatus.HostError;
            (double Damage, bool Cancelled) result;
            try
            {
                if (!owner.IsRouteEnabled(GameRouteOptions.BeforeDamage)) return (int)DecisionStatus.HostError;
                BeforeDamageInput value = *input;
                BeforeDamageProposal seed = *proposal;
                if (value.Victim < 0 || value.HasAttacker is not (0 or 1) ||
                    (value.HasAttacker != 0 && value.Attacker < 0) || value.VictimRole is < -128 or > 127 ||
                    value.VictimIsScp is not (0 or 1) || value.VictimGodMode is not (0 or 1) ||
                    seed.Cancelled is not (0 or 1) || !double.IsFinite(seed.Damage))
                    return (int)DecisionStatus.InvalidInput;
                result = owner.Notifications.BeforeDamage(in value, seed.Damage, seed.Cancelled != 0);
            }
            finally { owner.Exit(); }
            proposal->Damage = result.Damage;
            proposal->Cancelled = result.Cancelled ? 1 : 0;
            return (int)DecisionStatus.Ok;
        }
        catch (Exception) { return (int)DecisionStatus.HostError; }
    }
}
