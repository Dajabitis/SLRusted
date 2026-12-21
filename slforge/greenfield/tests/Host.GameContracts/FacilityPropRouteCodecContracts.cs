using SLForge.Greenfield.Game;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.SDK.Plugin;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    // Independent CLR contract only, registered after the exact route has an offer.
    private static void VerifyFacilityPropRouteCodecs()
    {
        VerifyFacilityPropPayloads();
        var costs = new List<string>();
        var failures = new List<Exception>();
        var host = new GameHost(ManagedNotificationSession.Bind,
            (id, operation, _) => costs.Add($"{id}:{operation}"), (_, _, failure) => failures.Add(failure));
        var active = Program.CreateProbeSource(typeof(FacilityPropCodecProbe));
        var idle = Program.CreateProbeSource(typeof(FacilityPropCodecIdleProbe));
        var sparse = new PlayerIdentityV1 { PlayerId = -7 };
        var live = new PlayerIdentityV1 { NetId = 88, PlayerId = -7, Incarnation = 92 };

        NotificationStatus Toy(PlayerIdentityV1 actor, uint id, int collider, int permitted, int destroyed) =>
            FacilityPropRouteCodecs.AdminToy(host.Notifications, actor, id, collider, permitted, destroyed);
        NotificationStatus Audio(uint id) => FacilityPropRouteCodecs.AudioLog(host.Notifications, id);

        try
        {
            host.Plugins.Load("fixture-idle", idle);
            Check(Toy(sparse, 41, 5, 0, 0) == NotificationStatus.Ok &&
                Audio(42) == NotificationStatus.Ok && costs.Count == 0,
                "Unsubscribed plugin must not be charged");

            host.Plugins.Load("fixture-active", active);
            var dirty = live;
            dirty.Reserved = 1;
            var negative = live;
            negative.ConnectionId = -1;
            Check(Toy(dirty, 41, 5, 1, 0) == NotificationStatus.InvalidInput &&
                Toy(negative, 41, 5, 1, 0) == NotificationStatus.InvalidInput &&
                Toy(live, 41, 5, 2, 0) == NotificationStatus.InvalidInput &&
                Toy(live, 41, 5, 0, 2) == NotificationStatus.InvalidInput &&
                Audio(0) == NotificationStatus.InvalidInput &&
                ReadFacilityPropWitness(host).Rows.Length == 0 && costs.Count == 0,
                "Malformed row must never dispatch or charge an active plugin");

            Check(Toy(sparse, 41, 5, 0, 0) == NotificationStatus.Ok &&
                Toy(live, 41, 6, 1, 0) == NotificationStatus.Ok &&
                Toy(live, 41, 5, 1, 1) == NotificationStatus.Ok &&
                Audio(42) == NotificationStatus.Ok, "Valid rows must reach the typed paths");
            var beforeReload = ReadFacilityPropWitness(host);
            Check(beforeReload.Rows.SequenceEqual(new[]
                {
                    "toy;0;0;-7;0;41;5;0;0",
                    "toy;0;88;-7;92;41;6;1;0",
                    "toy;0;88;-7;92;41;5;1;1",
                    "audio;42",
                }), "Copied rows must preserve identity, separate flags and order");
            Check(costs.SequenceEqual(new[]
                {
                    "fixture-active:admin_toy_interacted", "fixture-active:admin_toy_interacted",
                    "fixture-active:admin_toy_interacted", "fixture-active:audio_log_playback_started",
                }), "Only subscribed fixture charged with exact route labels");

            host.Plugins.Reload("fixture-active", active);
            Check(ReadFacilityPropWitness(host).Rows.Length == 0, "Reloaded subscriber must not inherit the previous trace");
            Check(Audio(uint.MaxValue) == NotificationStatus.Ok &&
                ReadFacilityPropWitness(host).Rows.SequenceEqual(new[] { "audio;4294967295" }) &&
                costs.Count == 5 && costs[^1] == "fixture-active:audio_log_playback_started",
                "New CLR plugin generation receives the new entity without replay or duplicate cost");

            host.Plugins.Unload("fixture-active");
            Check(Toy(live, 41, 6, 1, 0) == NotificationStatus.Ok &&
                Audio(43) == NotificationStatus.Ok && costs.Count == 5 && failures.Count == 0,
                "After retiring the subscribed plugin, an idle neighbor must not dispatch or charge");
        }
        finally { host.Plugins.StopAll(); }
        Console.WriteLine("PASS: slotless facility CLR codecs, typed witnesses and managed reload");
    }

    private static (long Generation, string[] Rows) ReadFacilityPropWitness(GameHost host)
    {
        using var view = host.Plugins.EnterCallbacks();
        for (int i = 0; i < view.Count; i++)
        {
            var item = view[i];
            if (item.Owner.Id != "fixture-active") continue;
            var rows = (string[])item.Instance.GetType().GetMethod(nameof(FacilityPropCodecProbe.Observe))!
                .Invoke(item.Instance, null)!;
            return (item.Owner.Number, rows);
        }
        throw new InvalidDataException("Active facility codec fixture is missing");
    }
}

public sealed class FacilityPropCodecIdleProbe : Plugin
{
    public override void OnEnabled() { }
}

public sealed class FacilityPropCodecProbe : Plugin
{
    private readonly List<string> rows = new();

    public override void OnEnabled()
    {
        Events.Facility.AdminToyInteracted(evt => rows.Add(FormattableString.Invariant(
            $"toy;{evt.ConnectionId};{evt.NetId};{evt.PlayerId};{evt.PlayerIncarnation};{evt.ToyNetId};{evt.ColliderId};{(evt.Permitted ? 1 : 0)};{(evt.Destroyed ? 1 : 0)}")));
        Events.Facility.AudioLogPlaybackStarted(evt => rows.Add(FormattableString.Invariant($"audio;{evt.AudioLogNetId}")));
    }

    public string[] Observe() => rows.ToArray();
}
