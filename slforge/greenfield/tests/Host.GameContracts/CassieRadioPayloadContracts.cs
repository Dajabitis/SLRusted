using System.Text;
using SLForge.Host.Game;
using SLForge.SDK.Events;
using SLForge.SDK.Features.Items;

namespace SLForge.Greenfield.GameContracts;

internal static unsafe partial class EmptyRosterContracts
{
    // Pure public value assertions; owner/extent and pointer admission are checked separately.
    private static void VerifyCassieRadioPayloads()
    {
        const string text = " A\0ё🙂 ";
        foreach (var mode in new[] { CassieSubtitleMode.None, CassieSubtitleMode.Automatic,
            CassieSubtitleMode.Custom, CassieSubtitleMode.Translation })
        {
            var bytes = Encoding.UTF8.GetBytes(text);
            Check(CassieRadioPayloads.TryCassie(bytes, 1, (int)mode, -0.0f, out var saved), "valid CASSIE");
            Array.Fill(bytes, (byte)'X');
            var evt = saved.ToEvent();
            Check(evt.Content == text && evt.Background && evt.SubtitleMode == mode &&
                BitConverter.SingleToUInt32Bits(evt.Priority) == 0x80000000u,
                "CASSIE keeps owned text (including NUL), mode and signed zero after input changes");
        }

        Check(CassieRadioPayloads.TryCassie(ReadOnlySpan<byte>.Empty, 0, 3, -1.0f, out var empty),
            "empty translation at queue time is valid");
        var termination = empty.ToEvent();
        Check(termination.Content == string.Empty && !termination.Background &&
            termination.SubtitleMode == CassieSubtitleMode.Translation && termination.Priority == -1.0f,
            "do not synthesize the spoken termination text or change its priority");

        var atCap = Encoding.UTF8.GetBytes(new string('é', CassieRadioPayloads.CassieMaxUtf8Bytes / 2));
        Check(atCap.Length == 65_536 && CassieRadioPayloads.TryCassie(atCap, 0, 1, float.MaxValue, out _),
            "exact UTF-8 byte limit");
        Array.Resize(ref atCap, atCap.Length + 1);
        Check(!CassieRadioPayloads.TryCassie(atCap, 0, 1, 0, out _), "cap plus one UTF-8 byte");
        foreach (byte[] malformed in new byte[][] { [0xC0, 0x80], [0xF0, 0x9F, 0x99], [0xED, 0xA0, 0x80] })
            Check(!CassieRadioPayloads.TryCassie(malformed, 0, 1, 0, out _), "invalid UTF-8 must not be sanitized");
        foreach (float badPriority in new[] { float.NaN, float.PositiveInfinity, float.NegativeInfinity })
            Check(!CassieRadioPayloads.TryCassie("x"u8, 0, 1, badPriority, out _), "nonfinite priority");
        foreach (int badBackground in new[] { -1, 2 })
            Check(!CassieRadioPayloads.TryCassie("x"u8, badBackground, 1, 0, out _), "noncanonical background");
        foreach (int badMode in new[] { -1, 4, int.MaxValue })
            Check(!CassieRadioPayloads.TryCassie("x"u8, 0, badMode, 0, out _), "invalid subtitle mode");

        foreach (int range in new[] { 0, 1, 2, 3, 255 })
        foreach (uint serial in new uint[] { 0, 42, ushort.MaxValue })
        {
            int enabled = range & 1;
            Check(CassieRadioPayloads.TryRadio(0, 0, -7, 0, serial, enabled, range, out var projected),
                "Named-compatible radio range/serial and partial actor");
            var evt = projected.ToEvent();
            Check(evt.IncarnationIdentity == new PlayerIncarnationIdentity(0, 0, -7, 0) &&
                evt.Serial == serial && evt.Enabled == (enabled == 1) &&
                (int)evt.Range == range && evt.ItemType == ItemTypeId.Radio,
                "radio copies each passive field; it neither resolves nor substitutes the stock range");
        }

        Check(CassieRadioPayloads.TryRadio(0, 88, -7, 92, 12, 1, 0, out var replacement) &&
            replacement.ToEvent().IncarnationIdentity == new PlayerIncarnationIdentity(0, 88, -7, 92),
            "once Session emits a new fact for a reused slot, preserve the new identity");
        foreach (int badRange in new[] { -1, 256, int.MaxValue })
            Check(!CassieRadioPayloads.TryRadio(0, 1, 2, 3, 4, 1, badRange, out _), "radio range out of byte domain");
        foreach (int badEnabled in new[] { -1, 2, int.MaxValue })
            Check(!CassieRadioPayloads.TryRadio(0, 1, 2, 3, 4, badEnabled, 1, out _), "noncanonical radio enabled");
        Check(!CassieRadioPayloads.TryRadio(0, 1, 2, 3, 65_536, 1, 1, out _), "radio serial out of u16 domain");
        Check(!CassieRadioPayloads.TryRadio(-1, 1, 2, 3, 4, 1, 1, out _), "no negative radio actor");
        Console.WriteLine("PASS: CASSIE and radio copies preserve committed native values");
    }
}
