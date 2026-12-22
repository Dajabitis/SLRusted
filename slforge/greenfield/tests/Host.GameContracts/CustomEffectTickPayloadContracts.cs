using System.Text;
using SLForge.Greenfield.Wire;
using SLForge.Host.Game;
using SLForge.SDK.Events;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    // Cold value leaf; not registered with any owner or test hub.
    private static void VerifyCustomEffectTickPayload()
    {
        byte[] bytes = Encoding.UTF8.GetBytes(" é\0β ");
        float negativeZero = BitConverter.Int32BitsToSingle(int.MinValue);
        var input = new CustomEffectPostV1
        {
            PlayerId = -9, TypeBytes = (uint)bytes.Length, InstanceGeneration = ulong.MaxValue,
            Intensity = -3f, Remaining = negativeZero,
        };
        Check(CustomEffectTickPayload.ValidHeader(in input), "Finite tick header with sparse identity");
        Check(CustomEffectTickPayload.TryCopy(in input, bytes, out var tick), "Exact tick value");
        CustomEffectTickedEvent ev = tick.ToEvent();
        Check(ev.IncarnationIdentity == new PlayerIncarnationIdentity(0, 0, -9, 0) &&
            ev.TypeId == " é\0β " && ev.InstanceGeneration == ulong.MaxValue &&
            ev.Intensity == -3f && BitConverter.SingleToInt32Bits(ev.RemainingSeconds) == int.MinValue,
            "Unchanged sparse actor, full type id and numeric bits");
        Array.Fill(bytes, (byte)'x');
        Check(tick.TypeId == ev.TypeId && ev.TypeId == " é\0β ", "Native source cannot mutate retained SDK value");

        byte[] bound = Encoding.UTF8.GetBytes(new string('é', (int)CustomEffectTickPayload.MaxTypeBytes / 2));
        var width = input;
        width.TypeBytes = (uint)bound.Length;
        Check(CustomEffectTickPayload.TryCopy(in width, bound, out _), "128 UTF8 bytes, not character count");
        width.TypeBytes++;
        Check(!CustomEffectTickPayload.ValidHeader(in width), "Reject 129 UTF8 bytes");
        width.TypeBytes = 1;
        Check(!CustomEffectTickPayload.TryCopy(in width, [0xff], out var badText) &&
            badText == default, "Malformed UTF8 rejected as an atomic value");
        Check(!CustomEffectTickPayload.TryCopy(in width, [], out _), "Exact borrowed extent");
        foreach (var bad in new[]
        {
            new CustomEffectPostV1 { TypeBytes = 1 },
            new CustomEffectPostV1 { TypeBytes = 1, InstanceGeneration = 1, ConnectionId = -1 },
            new CustomEffectPostV1 { TypeBytes = 1, InstanceGeneration = 1, Reserved = 1 },
            new CustomEffectPostV1 { TypeBytes = 1, InstanceGeneration = 1, Cause = 1 },
            new CustomEffectPostV1 { TypeBytes = 1, InstanceGeneration = 1, Intensity = float.NaN },
            new CustomEffectPostV1 { TypeBytes = 1, InstanceGeneration = 1, Remaining = float.PositiveInfinity },
            new CustomEffectPostV1 { TypeBytes = 1, InstanceGeneration = 1, Remaining = -float.Epsilon },
            new CustomEffectPostV1 { TypeBytes = 0, InstanceGeneration = 1 },
        })
            Check(!CustomEffectTickPayload.TryCopy(in bad, [65], out var rejected) &&
                rejected == default, "Malformed tick metadata must not partially materialize");
    }
}
