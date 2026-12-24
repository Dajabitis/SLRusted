using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.NextGen.Contracts;
using SLForge.NextGen.Runtime.Hosting;
using SLForge.SDK.Features.Players;

namespace SLForge.Host.Game;

public sealed partial class GameNotifications
{
    // Authoritative post-commit report from the native session. The native side only
    // calls this after it committed the health write; this method only forwards the
    // report to NextGen, uses the native id for correlation, and never synthesizes a
    // damage id, never commits and never retries.
    internal bool AfterDamage(in AfterDamagePostV1 input)
    {
        if (nextGenAfterDamage is null) return false;
        EntityId victim = HostCombatantIdentity.FromHost(
            input.Victim, input.VictimPlayerId, input.VictimNetId, input.VictimIncarnation);
        EntityId attacker = input.HasAttacker != 0
            ? HostCombatantIdentity.FromHost(
                input.Attacker, input.AttackerPlayerId, input.AttackerNetId, input.AttackerIncarnation)
            : EntityId.None;
        var args = new AfterDamageArgs(
            GameIngress.NativeDamageIdText(input.DamageId),
            victim,
            attacker,
            input.OriginalAmount,
            input.AppliedAmount,
            ((DamageKind)input.KindTag).ToString(),
            unchecked((long)input.VictimRevision),
            input.Killed != 0);
        // The bus isolates handler exceptions; the dispatcher reports owner-thread and
        // depth refusals without throwing into native. The native commit already stands.
        nextGenAfterDamage.Dispatch(args);
        return true;
    }
}
