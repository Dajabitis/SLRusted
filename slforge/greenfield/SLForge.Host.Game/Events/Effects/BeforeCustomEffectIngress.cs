using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using SLForge.Greenfield.Wire;

namespace SLForge.Greenfield.Game;

public static unsafe partial class GameIngress
{
    private static readonly UTF8Encoding StrictBeforeCustomEffectUtf8 = new(false, true);

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    internal static int BeforeCustomEffectApplied(nint token, PlayerIdentityV1* actor,
        byte* type, int typeBytes, CustomEffectProposal* proposal)
    {
        if (actor == null || proposal == null || type == null || typeBytes is < 1 or > 128)
            return (int)DecisionStatus.InvalidInput;
        try
        {
            if (!ManagedEventOwner.TryEnter(token, out var owner)) return (int)DecisionStatus.HostError;
            CustomEffectProposal result;
            try
            {
                if (!owner.BeforeCustomEffectEnabled) return (int)DecisionStatus.HostError;
                PlayerIdentityV1 value = *actor;
                CustomEffectProposal seed = *proposal;
                if (value.ConnectionId < 0 || value.Incarnation == 0 || value.Reserved != 0 ||
                    seed.Cancelled is not (0 or 1) || !float.IsFinite(seed.Intensity) ||
                    !float.IsFinite(seed.Duration) || !float.IsFinite(seed.HealPerSec))
                    return (int)DecisionStatus.InvalidInput;
                string typeId = StrictBeforeCustomEffectUtf8.GetString(new ReadOnlySpan<byte>(type, typeBytes));
                result = owner.Notifications.BeforeCustomEffectApplied(value, typeId, seed);
            }
            finally { owner.Exit(); }
            *proposal = result;
            return (int)DecisionStatus.Ok;
        }
        catch (DecoderFallbackException) { return (int)DecisionStatus.InvalidInput; }
        catch (Exception) { return (int)DecisionStatus.HostError; }
    }
}
