using SLForge.Host.Game;
using SLForge.SDK.Events;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    // Registered with the managed test entrypoint only when the future private cohort lands.
    private static void VerifyFacilityPropPayloads()
    {
        Check(FacilityPropPayloads.TryAdminToy(0, 0, -7, 0, 41, 5, 0, 0, out var denied),
            "denied but handled toy interaction is still observable");
        var first = denied.ToEvent();
        Check(first.IncarnationIdentity == new PlayerIncarnationIdentity(0, 0, -7, 0) &&
            first.ToyNetId == 41 && first.ColliderId == 5 && !first.Permitted && !first.Destroyed,
            "sparse identity, raw target/collider and denial are retained");

        Check(FacilityPropPayloads.TryAdminToy(0, 88, -7, 92, 41, 5, 1, 0, out var allowed) &&
            allowed.ToEvent().Permitted && !allowed.ToEvent().Destroyed, "allowing a toy action need not destroy it");
        Check(FacilityPropPayloads.TryAdminToy(0, 88, -7, 92, 41, 5, 1, 1, out var removed),
            "valid committed destruction");
        var last = removed.ToEvent();
        Check(last.IncarnationIdentity == new PlayerIncarnationIdentity(0, 88, -7, 92) &&
            last.ToyNetId == 41 && last.ColliderId == 5 && last.Permitted && last.Destroyed &&
            first.PlayerIncarnation == 0 && !first.Destroyed, "observations are not rewritten on a reused slot");

        // Match the broad Named payload boundary; these values are not stock Remove claims.
        Check(FacilityPropPayloads.TryAdminToy(0, 0, -7, 0, 0, int.MinValue, 0, 1, out var scalar) &&
            scalar.ToEvent().ToyNetId == 0 && scalar.ToEvent().ColliderId == int.MinValue &&
            !scalar.ToEvent().Permitted && scalar.ToEvent().Destroyed, "two raw flags and signed collider preserved");
        Check(FacilityPropPayloads.TryAdminToy(0, 0, -7, 0, uint.MaxValue, int.MaxValue, 1, 0, out var high) &&
            high.ToEvent().ToyNetId == uint.MaxValue && high.ToEvent().ColliderId == int.MaxValue,
            "transport values are not clamped to a particular stock prefab collider range");
        foreach (int bad in new[] { -1, 2, int.MaxValue })
        {
            Check(!FacilityPropPayloads.TryAdminToy(0, 1, 2, 3, 4, 5, bad, 0, out _),
                "noncanonical permission encoding");
            Check(!FacilityPropPayloads.TryAdminToy(0, 1, 2, 3, 4, 5, 0, bad, out _),
                "noncanonical destroyed encoding");
        }
        Check(!FacilityPropPayloads.TryAdminToy(-1, 1, 2, 3, 4, 5, 1, 1, out _), "negative actor");

        Check(!FacilityPropPayloads.TryAudioLog(0, out _), "zero is not an AudioLog id");
        Check(FacilityPropPayloads.TryAudioLog(42, out var oldLog), "valid first AudioLog id");
        Check(FacilityPropPayloads.TryAudioLog(uint.MaxValue, out var newLog), "valid distinct AudioLog id");
        var firstPlayback = oldLog.ToEvent();
        var laterPlayback = newLog.ToEvent();
        Check(firstPlayback.AudioLogNetId == 42 && laterPlayback.AudioLogNetId == uint.MaxValue,
            "separate committed events retain their own facility-local ids");
        Console.WriteLine("PASS: facility prop observations preserve exact copied values");
    }
}
