using System.Diagnostics;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

namespace SlForge.Examples.MedkitPulse;

/// <summary>One opt-in HP-only medical pulse, not a full injury system.</summary>
public sealed class MedkitPulsePlugin : Plugin
{
    const float PulseHp = 1f;
    static readonly TimeSpan TreatmentDelay = TimeSpan.FromSeconds(3);
    static readonly TimeSpan LeaseLimit = TimeSpan.FromSeconds(20);

    enum Phase { Armed, ValidateStart, Eligible, Suppressed, Scheduled }

    sealed class UseLease(PlayerIncarnationIdentity patient)
    {
        public readonly PlayerIncarnationIdentity Patient = patient;
        public readonly long ArmedAt = Stopwatch.GetTimestamp();
        public uint Serial;
        public Phase Phase;
        public IDisposable? Timer;
        public bool Expired => Stopwatch.GetElapsedTime(ArmedAt) >= LeaseLimit;
    }

    UseLease? lease;

    public override void OnEnabled()
    {
        Patches.Medkit.OnActivation(Decide);
        Events.Inventory.ItemUseStarted(Started);
        Events.Inventory.ItemUseCompleted(Completed);
        Events.Inventory.ItemUseCancelled(Cancelled);
        Events.Server.RoundRestarted(_ => Clear());
        Events.Player.Leaving(e =>
        {
            if (lease?.Patient == e.IncarnationIdentity) Clear();
        });
        Events.Player.RoleChanged(e =>
        {
            if (lease is { } current && current.Patient.ConnectionId == e.ConnectionId &&
                current.Patient.Incarnation != e.PlayerIncarnation) Clear();
        });
        Commands.Register("medkit-pulse", invocation =>
        {
            if (invocation.Args.Count != 0) return "Usage: medkit-pulse";
            return TryPostForSender(invocation, Arm)
                ? "Medkit pulse arm queued." : "Use this command as a player.";
        });
    }

    void Arm(Player patient)
    {
        if (lease is { } old && (old.Expired || !old.Patient.TryResolve(out _))) Clear();
        if (lease is not null || !Eligible(patient) ||
            !PlayerIncarnationIdentity.TryCapture(patient, out var identity) || !identity.IsComplete)
            return;
        lease = new UseLease(identity);
    }

    static bool Eligible(Player patient) =>
        patient.Role.TryRead(out var role) && role.IsAlive &&
        patient.Stats.TryGetHealth(out float hp) && patient.Stats.TryGetMaxHealth(out float max) &&
        float.IsFinite(hp) && float.IsFinite(max) && hp > 0 &&
        max - hp > 0 && max - hp <= PulseHp;

    void Started(ItemUseStartedEvent ev)
    {
        if (lease is not { Phase: Phase.Armed } current || ev.ItemType != ItemTypeId.Medkit ||
            ev.Serial == 0 || current.Patient != ev.IncarnationIdentity) return;
        if (current.Expired) { Clear(); return; }

        current.Serial = ev.Serial;
        current.Phase = Phase.ValidateStart;
        if (!TryPostToOwner(() =>
        {
            if (!ReferenceEquals(current, lease) || current.Phase != Phase.ValidateStart) return;
            if (current.Expired || !current.Patient.TryResolve(out var patient) || !Eligible(patient))
            {
                Clear();
                return;
            }
            current.Phase = Phase.Eligible;
        })) Clear();
    }

    MedkitDecision Decide(MedkitActivation e)
    {
        if (lease is not { Phase: Phase.Eligible } current || current.Expired ||
            current.Patient.ConnectionId != e.ConnectionId || current.Patient.Incarnation != e.PlayerIncarnation ||
            current.Serial != e.Serial || e.VanillaInstantHeal != 65f || !e.VanillaCleanses)
            return MedkitDecision.UseVanilla;
        // Only record that this precise use had its native payload suppressed.
        // Do not resolve the player or write health inside the policy.
        current.Phase = Phase.Suppressed;
        return MedkitDecision.SuppressVanillaPayload;
    }

    static bool Matches(UseLease current, ItemUseEvent ev) =>
        ev.ItemType == ItemTypeId.Medkit && current.Serial != 0 && current.Serial == ev.Serial &&
        current.Patient == ev.IncarnationIdentity;

    void Cancelled(ItemUseCancelledEvent ev)
    {
        if (lease is { } current && current.Phase != Phase.Scheduled && Matches(current, ev))
            Clear();
    }

    void Completed(ItemUseCompletedEvent ev)
    {
        if (lease is not { } current || current.Phase == Phase.Scheduled || !Matches(current, ev)) return;
        if (current.Phase != Phase.Suppressed || current.Expired ||
            ev.CustomTypeId is not null || ev.CustomGeneration != 0 || ev.CustomTypeGeneration != 0)
        {
            Clear();
            return;
        }

        // Claim completion once before starting the timer. A duplicate replay
        // cannot schedule again, including while the first callback is pending.
        current.Phase = Phase.Scheduled;
        try { current.Timer = RunOnce(TreatmentDelay, () => Treat(current)); }
        catch { Clear(); throw; }
    }

    void Treat(UseLease current)
    {
        if (!ReferenceEquals(lease, current) || current.Phase != Phase.Scheduled) return;
        lease = null; // Claim the single pulse before any live game call.
        if (current.Expired || !current.Patient.TryResolve(out var patient) || !Eligible(patient)) return;
        _ = patient.Stats.TryHeal(PulseHp);
    }

    void Clear()
    {
        var old = lease;
        lease = null;
        old?.Timer?.Dispose();
    }

    public override void OnDisabled() => Clear();
}
