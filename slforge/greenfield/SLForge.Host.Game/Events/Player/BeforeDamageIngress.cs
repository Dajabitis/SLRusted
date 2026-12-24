using System.Globalization;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    // Stable text form of the native admission id. BeforeDamage and AfterDamage must
    // use the exact same spelling so NextGen handlers can correlate the pair.
    internal static string NativeDamageIdText(ulong damageId) =>
        "native-dmg-" + damageId.ToString("D20", CultureInfo.InvariantCulture);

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
                if (value.Victim == -1 || value.HasAttacker is not (0 or 1) ||
                    (value.HasAttacker != 0 && value.Attacker == -1) || value.VictimRole is < -128 or > 127 ||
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

    // Additive v2 ingress: identical to v1 plus the native admission id. The old
    // BeforeDamage callback stays available for hosts that negotiated only the
    // shorter table; this one is advertised only at the appended offset.
    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int BeforeDamageWithId(
        nint token, BeforeDamageInputV2* input, BeforeDamageProposal* proposal)
    {
        if (input == null || proposal == null) return (int)DecisionStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnter(token, out var owner)) return (int)DecisionStatus.HostError;
            (double Damage, bool Cancelled) result;
            try
            {
                if (!owner.IsRouteEnabled(GameRouteOptions.BeforeDamage)) return (int)DecisionStatus.HostError;
                BeforeDamageInputV2 raw = *input;
                BeforeDamageProposal seed = *proposal;
                if (raw.Victim == -1 || raw.HasAttacker is not (0 or 1) ||
                    (raw.HasAttacker != 0 && raw.Attacker == -1) || raw.VictimRole is < -128 or > 127 ||
                    raw.VictimIsScp is not (0 or 1) || raw.VictimGodMode is not (0 or 1) ||
                    seed.Cancelled is not (0 or 1) || !double.IsFinite(seed.Damage) || raw.DamageId == 0)
                    return (int)DecisionStatus.InvalidInput;
                BeforeDamageInput value = new()
                {
                    VictimIncarnation = raw.VictimIncarnation,
                    AttackerIncarnation = raw.AttackerIncarnation,
                    Victim = raw.Victim,
                    VictimNetId = raw.VictimNetId,
                    VictimPlayerId = raw.VictimPlayerId,
                    Attacker = raw.Attacker,
                    AttackerNetId = raw.AttackerNetId,
                    AttackerPlayerId = raw.AttackerPlayerId,
                    HasAttacker = raw.HasAttacker,
                    KindTag = raw.KindTag,
                    Translation = raw.Translation,
                    VictimRole = raw.VictimRole,
                    VictimIsScp = raw.VictimIsScp,
                    VictimGodMode = raw.VictimGodMode,
                };
                result = owner.Notifications.BeforeDamage(
                    in value, seed.Damage, seed.Cancelled != 0, NativeDamageIdText(raw.DamageId));
            }
            finally { owner.Exit(); }
            proposal->Damage = result.Damage;
            proposal->Cancelled = result.Cancelled ? 1 : 0;
            return (int)DecisionStatus.Ok;
        }
        catch (Exception) { return (int)DecisionStatus.HostError; }
    }
}
