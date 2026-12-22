using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.SDK.Events;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    // Cold value boundary: coordinator registers this method on a future exact integration.
    private static void VerifyItemPostPayloads()
    {
        var actor = new PlayerIdentityV1 { ConnectionId = 3, NetId = 19, PlayerId = -7, Incarnation = 12 };
        var identity = new PlayerIncarnationIdentity(3, 19, -7, 12);
        var sparse = new PlayerIdentityV1 { ConnectionId = 0, NetId = 0, PlayerId = -7, Incarnation = 0 };
        var sparseIdentity = new PlayerIncarnationIdentity(0, 0, -7, 0);
        var afterDeath = actor;
        afterDeath.Incarnation = 13;
        var postDeathIdentity = new PlayerIncarnationIdentity(3, 19, -7, 13);
        float negativeZero = BitConverter.Int32BitsToSingle(int.MinValue);
        float firstPositive = BitConverter.Int32BitsToSingle(1);

        for (int charged = 0; charged <= 1; charged++)
        for (int hit = 0; hit <= 1; hit++)
        foreach (float amount in new[] { 0f, negativeZero, firstPositive, 50f, 200f, float.MaxValue })
        {
            Check(ItemPostPayloads.TryJailbirdAttacked(actor, ushort.MaxValue, charged, hit, amount, out var swing),
                "valid Jailbird values");
            JailbirdAttackedEvent args = swing.ToEvent();
            Check(args.IncarnationIdentity == identity && args.Serial == ushort.MaxValue &&
                args.Charged == (charged == 1) && args.HitPlayer == (hit == 1) &&
                BitConverter.SingleToInt32Bits(args.Damage) == BitConverter.SingleToInt32Bits(amount),
                "Jailbird must preserve copied actor, flags, full serial and exact damage bits");
        }
        foreach (int bad in new[] { -1, 2, 256, int.MaxValue })
        {
            Check(!ItemPostPayloads.TryJailbirdAttacked(actor, 7, bad, 0, 0, out var chargeOut) &&
                chargeOut == default, "bad charge bit must reject without a partial value");
            Check(!ItemPostPayloads.TryJailbirdAttacked(actor, 7, 0, bad, 0, out var hitOut) &&
                hitOut == default, "bad hit bit must reject without a partial value");
        }
        foreach (float bad in new[] { -firstPositive, -1f, float.NaN, float.NegativeInfinity, float.PositiveInfinity })
            Check(!ItemPostPayloads.TryJailbirdAttacked(actor, 7, 0, 0, bad, out var rejected) &&
                rejected == default, "bad Jailbird damage must reject without a partial value");

        Check(ItemPostPayloads.TryJailbirdExploded(actor, 0, out var bird), "valid Jailbird explosion");
        JailbirdExplodedEvent birdArgs = bird.ToEvent();
        Check(birdArgs.IncarnationIdentity == identity && birdArgs.Serial == 0,
            "zero serial remains valid for the copied Jailbird explosion");
        Check(ItemPostPayloads.TryMicroHidExploded(afterDeath, 51, out var hid), "valid Micro-HID overcharge");
        MicroHidExplodedEvent hidArgs = hid.ToEvent();
        Check(hidArgs.IncarnationIdentity == postDeathIdentity && hidArgs.Serial == 51,
            "overcharge must preserve the already observed spectator incarnation");

        foreach (float readiness in new[] { 0f, negativeZero, firstPositive, .35f,
            BitConverter.Int32BitsToSingle(0x3f7fffff), 1f })
        {
            Check(ItemPostPayloads.TryMicroHidWindDown(actor, 51, readiness, out var down),
                "valid Micro-HID readiness");
            MicroHidWindDownEvent args = down.ToEvent();
            Check(args.IncarnationIdentity == identity && args.Serial == 51 &&
                BitConverter.SingleToInt32Bits(args.Readiness) == BitConverter.SingleToInt32Bits(readiness),
                "wind-down is a different typed observation and preserves exact readiness bits");
        }
        foreach (float bad in new[] { -firstPositive, BitConverter.Int32BitsToSingle(0x3f800001),
            float.NaN, float.NegativeInfinity, float.PositiveInfinity })
            Check(!ItemPostPayloads.TryMicroHidWindDown(actor, 51, bad, out var rejected) &&
                rejected == default, "bad readiness must reject without a partial value");

        Check(ItemPostPayloads.TryJailbirdAttacked(sparse, 0, 0, 0, 0, out var sparseSwing) &&
            sparseSwing.ToEvent().IncarnationIdentity == sparseIdentity, "sparse Jailbird swing actor");
        Check(ItemPostPayloads.TryJailbirdExploded(sparse, ushort.MaxValue, out var sparseBird) &&
            sparseBird.ToEvent().IncarnationIdentity == sparseIdentity, "sparse Jailbird explosion actor");
        Check(ItemPostPayloads.TryMicroHidExploded(sparse, 0, out var sparseExplosion) &&
            sparseExplosion.ToEvent().IncarnationIdentity == sparseIdentity, "sparse Micro-HID explosion actor");
        Check(ItemPostPayloads.TryMicroHidWindDown(sparse, ushort.MaxValue, 0, out var sparseDown) &&
            sparseDown.ToEvent().IncarnationIdentity == sparseIdentity, "sparse Micro-HID wind-down actor");

        var negative = actor;
        negative.ConnectionId = -1;
        var reserved = actor;
        reserved.Reserved = 1;
        foreach (var bad in new[] { negative, reserved })
            VerifyRejectedItemSubject(bad, 51);
        VerifyRejectedItemSubject(actor, (uint)ushort.MaxValue + 1);
        VerifyRejectedItemSubject(actor, uint.MaxValue);

        Console.WriteLine("PASS: item post values #66/#67/#72/#73 retain exact typed observations");
    }

    private static void VerifyRejectedItemSubject(PlayerIdentityV1 actor, uint serial)
    {
        Check(!ItemPostPayloads.TryJailbirdAttacked(actor, serial, 1, 1, 4, out var swing) && swing == default,
            "invalid actor/serial in Jailbird swing");
        Check(!ItemPostPayloads.TryJailbirdExploded(actor, serial, out var bird) && bird == default,
            "invalid actor/serial in Jailbird explosion");
        Check(!ItemPostPayloads.TryMicroHidExploded(actor, serial, out var hid) && hid == default,
            "invalid actor/serial in Micro-HID explosion");
        Check(!ItemPostPayloads.TryMicroHidWindDown(actor, serial, 1, out var down) && down == default,
            "invalid actor/serial in Micro-HID wind-down");
    }
}
