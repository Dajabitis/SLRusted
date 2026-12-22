using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.SDK.Events;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    // Cold value boundary; the pointer, owner and offer checks run separately.
    private static void VerifyLocalObservationPayloads()
    {
        var actor = new PlayerIdentityV1 { ConnectionId = 0, NetId = 19, PlayerId = -7, Incarnation = 8 };
        for (int state = 0; state <= 5; state++)
        {
            Check(LocalObservationPayloads.TryLandline(actor, 41, state, out var projected), "valid phone state");
            LandlineUsedEvent args = projected.ToEvent();
            Check(args.ConnectionId == 0 && args.NetId == 19 && args.PlayerId == -7 &&
                args.PlayerIncarnation == 8 && args.PhoneNetId == 41 && (int)args.State == state,
                "landline must materialize exact public values");
        }
        foreach (int state in new[] { -1, 6, 256, int.MaxValue })
            Check(!LocalObservationPayloads.TryLandline(actor, 41, state, out _), "invalid phone state");
        var sparseActor = actor;
        sparseActor.NetId = 0;
        sparseActor.Incarnation = 0;
        Check(LocalObservationPayloads.TryLandline(sparseActor, 0, 0, out var sparseLandline), "partial actor is passive data");
        var sparsePhone = sparseLandline.ToEvent();
        Check(sparsePhone.ConnectionId == 0 && sparsePhone.NetId == 0 && sparsePhone.PlayerIncarnation == 0 &&
            sparsePhone.PhoneNetId == 0 && sparsePhone.PlayerId == -7, "missing fields and raw phone id must survive unchanged");

        var oldGone = new LocalObservationPayloads.TargetFields(70, -1, 0, 0);
        var current = new LocalObservationPayloads.TargetFields(71, 0, -3, 18);
        Check(LocalObservationPayloads.TrySpectating(actor, oldGone, current, out var spectral), "old raw id survives disconnect");
        SpectatingTargetChangedEvent moved = spectral.ToEvent();
        Check(moved.PreviousTargetNetId == 70 && moved.PreviousTargetIdentity is null &&
            moved.NewTargetNetId == 71 && moved.NewTargetIdentity == new PlayerIncarnationIdentity(0, 71, -3, 18),
            "previous/current raw ids and independent nullable identities must not be interchanged");
        var cleared = new LocalObservationPayloads.TargetFields(0, -1, 0, 0);
        Check(LocalObservationPayloads.TrySpectating(actor, current, cleared, out var clear), "valid cleared selection");
        var clearedEvent = clear.ToEvent();
        Check(clearedEvent.PreviousTargetNetId == 71 &&
            clearedEvent.PreviousTargetIdentity == new PlayerIncarnationIdentity(0, 71, -3, 18) &&
            clearedEvent.NewTargetNetId == 0 && clearedEvent.NewTargetIdentity is null, "valid clear preserves previous actor");
        Check(LocalObservationPayloads.TrySpectating(actor, cleared, cleared, out _), "projection does not filter valid raw pairs");
        foreach (var malformed in new[]
        {
            oldGone with { ConnectionId = -2 }, oldGone with { PlayerId = 9 },
            oldGone with { Incarnation = 9 },
        })
        {
            Check(!LocalObservationPayloads.TrySpectating(actor, malformed, current, out _), "invalid prior identity");
            Check(!LocalObservationPayloads.TrySpectating(actor, oldGone, malformed, out _), "invalid new identity");
        }
        actor.Reserved = 1;
        Check(!LocalObservationPayloads.TrySpectating(actor, oldGone, current, out _), "dirty actor reserved field");
        Check(!LocalObservationPayloads.TryLandline(actor, 41, 0, out _), "dirty phone actor reserved field");
        actor.Reserved = 0;
        actor.ConnectionId = -1;
        Check(!LocalObservationPayloads.TryLandline(actor, 41, 0, out _), "negative actor connection");
        actor.ConnectionId = 0;
        actor.Incarnation = 0;
        var sparseTarget = current with { RawNetId = 0, Incarnation = 0 };
        Check(LocalObservationPayloads.TrySpectating(actor, oldGone, sparseTarget, out var sparseSpectating),
            "partial observer and present-but-sparse target are valid observations");
        var sparseSelection = sparseSpectating.ToEvent();
        Check(sparseSelection.PlayerIncarnation == 0 && sparseSelection.NewTargetNetId == 0 &&
            sparseSelection.NewTargetIdentity == new PlayerIncarnationIdentity(0, 0, -3, 0),
            "partial present target is not the absent sentinel; do not resolve or upgrade it");
        Console.WriteLine("PASS: local observations #42/#54 exact committed values and raw identity compatibility");
    }
}
