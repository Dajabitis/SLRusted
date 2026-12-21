using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

namespace SlForge.Examples.MedkitRefill;

/// <summary>One opt-in stock Medkit refill; native use, healing and cleansing remain unchanged.</summary>
public sealed class MedkitRefillPlugin : Plugin
{
    enum Phase { Held, Consumed, Queued }

    sealed class Enrollment(PlayerIncarnationIdentity patient, ushort serial, bool refillRemaining)
    {
        public readonly PlayerIncarnationIdentity Patient = patient;
        public readonly ushort Serial = serial;
        public readonly bool RefillRemaining = refillRemaining;
        public Phase Phase;
    }

    Enrollment? enrolled;
    // Refills cannot be enrolled again even if dropped and picked up in this round.
    // A wrapped serial already present here is conservatively ineligible.
    readonly HashSet<ushort> issuedThisRound = new();

    public override void OnEnabled()
    {
        Events.Inventory.ItemRemoved(Removed);
        Events.Inventory.ItemUseCompleted(Completed);
        Events.Inventory.ItemDropped(e =>
        {
            if (Matches(e.IncarnationIdentity, e.Serial, e.ItemType)) enrolled = null;
        });
        Events.Player.Leaving(e =>
        {
            if (enrolled?.Patient == e.IncarnationIdentity) enrolled = null;
        });
        Events.Player.RoleChanged(e =>
        {
            if (enrolled is { } current && current.Patient.ConnectionId == e.ConnectionId &&
                current.Patient.Incarnation != e.PlayerIncarnation) enrolled = null;
        });
        Events.Server.RoundRestarted(_ => Clear());
        Commands.Register("medkit-refill", invocation =>
        {
            if (invocation.Args.Count != 0) return "Usage: medkit-refill";
            return TryPostForSender(invocation, Enroll)
                ? "Medkit refill enrollment queued." : "Use this command as a player.";
        });
    }

    void Enroll(Player player)
    {
        if (enrolled is not null || !player.Role.TryRead(out var role) || !role.IsAlive ||
            !PlayerIncarnationIdentity.TryCapture(player, out var identity) || !identity.IsComplete)
            return;

        var inventory = player.Inventory;
        if (inventory.CurrentSerial is not ushort serial || serial == 0 || issuedThisRound.Contains(serial))
            return;

        bool found = false;
        foreach (var entry in inventory.Snapshots)
        {
            if (entry.Type != ItemTypeId.Medkit) continue;
            if (found || entry.Serial != serial) return;
            found = true;
        }

        // Appearance alone does not establish stock identity. A copied
        // completion snapshot must confirm it before any grant is queued.
        if (found) enrolled = new Enrollment(identity, serial, refillRemaining: true);
    }

    bool Matches(PlayerIncarnationIdentity patient, uint serial, ItemTypeId type) =>
        type == ItemTypeId.Medkit && enrolled is { } current &&
        current.Patient == patient && current.Serial == serial;

    void Removed(ItemRemovedEvent ev)
    {
        if (!Matches(ev.IncarnationIdentity, ev.Serial, ev.ItemType) || enrolled is not { } current)
            return;
        if (ev.Cause != ItemRemovalCause.Consumed)
        {
            enrolled = null;
            return;
        }
        // The current host drains inventory removals before use completions.
        // Cancellation does not consume, so it leaves the enrollment unchanged.
        if (current.Phase == Phase.Held) current.Phase = Phase.Consumed;
    }

    void Completed(ItemUseCompletedEvent ev)
    {
        if (!Matches(ev.IncarnationIdentity, ev.Serial, ev.ItemType) ||
            enrolled is not { Phase: Phase.Consumed } current)
            return;
        if (!current.RefillRemaining || ev.CustomTypeId is not null || ev.CustomState is not null ||
            ev.CustomGeneration != 0 || ev.CustomTypeGeneration != 0)
        {
            enrolled = null;
            return;
        }

        // Claim the real consumption once. Live inventory is only accessed in
        // the owner task, with the original player life still valid.
        current.Phase = Phase.Queued;
        if (!TryPostToOwner(() => Refill(current))) enrolled = null;
    }

    void Refill(Enrollment current)
    {
        if (!ReferenceEquals(enrolled, current) || current.Phase != Phase.Queued) return;
        enrolled = null; // No retry or second grant even if selection fails.
        if (!current.Patient.TryResolve(out var player) ||
            !player.Role.TryRead(out var role) || !role.IsAlive)
            return;

        var inventory = player.Inventory;
        // Only the unambiguous single-Medkit case is covered. Do not select
        // over another item chosen during the owner-queue delay.
        if (inventory.CurrentSerial is not null) return;
        foreach (var entry in inventory.Snapshots)
            if (entry.Serial == current.Serial || entry.Type == ItemTypeId.Medkit) return;

        if (!inventory.TryGive(ItemTypeId.Medkit, out ushort replacement) || replacement == 0) return;
        issuedThisRound.Add(replacement);
        if (replacement == current.Serial) return; // Cannot prove a distinct serial after wrap.
        enrolled = new Enrollment(current.Patient, replacement, refillRemaining: false);
        if (inventory.CurrentSerial is null) _ = inventory.TrySelect(replacement);
    }

    void Clear()
    {
        enrolled = null;
        issuedThisRound.Clear();
    }

    public override void OnDisabled() => Clear();
}
