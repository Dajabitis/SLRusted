using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;
using SLForge.SDK.Features.Players;
using SLForge.SDK.Plugin;

namespace SlForge.Examples.NvdAds;

/// <summary>Observe one opted-in NVD-like ADS signal. Does not change the game.</summary>
public sealed class NvdAdsPilot : Plugin
{
    sealed class Sample(PlayerIncarnationIdentity owner, ushort serial)
    {
        public readonly PlayerIncarnationIdentity Owner = owner;
        public readonly ushort Serial = serial;
        public bool? Aimed;
        public uint Transitions;
    }

    readonly List<IDisposable> registrations = new(8);
    Sample? sample;

    public override void OnEnabled()
    {
        registrations.Add(Events.Firearm.FirearmAdsChanged(Observe));
        registrations.Add(Events.Inventory.ItemSelected(e =>
        {
            if (sample is { } active && active.Owner == e.IncarnationIdentity && active.Serial != e.Serial)
                sample = null;
        }));
        registrations.Add(Events.Inventory.ItemDropped(e => ForgetItem(e.IncarnationIdentity, e.Serial)));
        registrations.Add(Events.Inventory.ItemRemoved(e => ForgetItem(e.IncarnationIdentity, e.Serial)));
        registrations.Add(Events.Player.RoleChanged(e =>
        {
            if (sample?.Owner.ConnectionId == e.ConnectionId) sample = null;
        }));
        registrations.Add(Events.Player.Leaving(e =>
        {
            if (sample?.Owner == e.IncarnationIdentity) sample = null;
        }));
        registrations.Add(Events.Server.RoundRestarted(_ => sample = null));
        registrations.Add(Commands.Register("nvd-ads-pilot", Command));
    }

    string Command(PluginCommandContext invocation)
    {
        if (invocation.Args.Count != 1) return "Usage: nvd-ads-pilot enroll|status";
        if (invocation.Args[0].Equals("enroll", StringComparison.OrdinalIgnoreCase))
            return TryPostForSender(invocation, Enroll)
                ? "NVD ADS enrollment queued." : "Use this command as a player.";
        if (!invocation.Args[0].Equals("status", StringComparison.OrdinalIgnoreCase))
            return "Usage: nvd-ads-pilot enroll|status";
        if (sample is not { } active || active.Owner.ConnectionId != invocation.ConnectionId
            || active.Owner.Incarnation != invocation.PlayerIncarnation)
            return "NVD ADS: not enrolled.";
        string state = active.Aimed is true ? "on" : active.Aimed is false ? "off" : "waiting";
        return FormattableString.Invariant($"NVD ADS: {state} ({active.Transitions}).");
    }

    void Enroll(Player player)
    {
        if (sample is not null || !player.Role.TryRead(out var role) || !role.IsAlive
            || !PlayerIncarnationIdentity.TryCapture(player, out var owner) || !owner.IsComplete
            || !player.Inventory.TryGetCurrentItem(out var held)
            || !held.TryReadSnapshot(out var appearance) || appearance.Type != ItemTypeId.GunCom18)
            return;
        // This is an explicit demo binding, not identification of the original NVD custom item.
        // An already aimed item is initially unknown; never invent a state without an ADS edge.
        sample = new Sample(owner, held.Serial);
    }

    void Observe(FirearmAdsChangedEvent edge)
    {
        if (sample is not { } active || active.Owner != edge.Player || active.Serial != edge.Serial
            || edge.ItemType != (int)ItemTypeId.GunCom18 || active.Aimed == edge.Aimed)
            return;
        active.Aimed = edge.Aimed;
        if (active.Transitions < uint.MaxValue) active.Transitions++;
    }

    void ForgetItem(PlayerIncarnationIdentity owner, uint serial)
    {
        if (sample is { } active && active.Owner == owner && active.Serial == serial)
            sample = null;
    }

    public override void OnDisabled()
    {
        sample = null;
        for (int i = registrations.Count - 1; i >= 0; i--) registrations[i].Dispose();
        registrations.Clear();
    }
}
