using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.SDK.Events;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    // Cold value boundary: coordinator registers alongside a future accepted ABI.
    private static void VerifyScp049ResurrectionPostPayload()
    {
        var doctor = new PlayerIdentityV1
        {
            ConnectionId = 0, NetId = uint.MaxValue, PlayerId = -7, Incarnation = ulong.MaxValue,
        };
        var revived = new PlayerIdentityV1
        {
            ConnectionId = 4, NetId = 101, PlayerId = 0, Incarnation = 32,
        };
        var expectedDoctor = new PlayerIncarnationIdentity(0, uint.MaxValue, -7, ulong.MaxValue);
        var expectedRevived = new PlayerIncarnationIdentity(4, 101, 0, 32);

        Check(Scp049ResurrectionPostPayload.TryDecode(doctor, revived, out var payload),
            "complete copied SCP-049 identities");
        Scp049ResurrectionCompletedEvent args = payload.ToEvent();
        Check(args.Doctor == expectedDoctor && args.Revived == expectedRevived,
            "doctor and revived identity fields may not be swapped or narrowed");
        var later = revived;
        later.Incarnation = 33;
        Check(Scp049ResurrectionPostPayload.TryDecode(doctor, later, out var subsequent) &&
            subsequent.ToEvent().Revived.Incarnation == 33, "subsequent committed life stays distinct");
        Check(args.Revived == expectedRevived && payload.ToEvent().Revived == expectedRevived,
            "later conversion must not rewrite earlier copied values");

        var negative = doctor;
        negative.ConnectionId = -1;
        var noNet = doctor;
        noNet.NetId = 0;
        var noIncarnation = doctor;
        noIncarnation.Incarnation = 0;
        var reserved = doctor;
        reserved.Reserved = 1;
        foreach (var malformed in new[] { negative, noNet, noIncarnation, reserved })
        {
            Check(!Scp049ResurrectionPostPayload.TryDecode(malformed, revived, out var badDoctor) &&
                badDoctor == default, "bad doctor must reject before any partial value is materialized");
            Check(!Scp049ResurrectionPostPayload.TryDecode(doctor, malformed, out var badRevived) &&
                badRevived == default, "bad revived player must reject as a whole value");
        }

        // Match Named's value-level policy; this is not an allowed stock
        // self-conversion case. Distinct lives are proved at the actual producer.
        Check(Scp049ResurrectionPostPayload.TryDecode(doctor, doctor, out var identical) &&
            identical.ToEvent().Doctor == expectedDoctor && identical.ToEvent().Revived == expectedDoctor,
            "do not add a relationship/liveness check absent from the Named value boundary");
        Console.WriteLine("PASS: SCP-049 resurrection exact complete copied identities");
    }
}
