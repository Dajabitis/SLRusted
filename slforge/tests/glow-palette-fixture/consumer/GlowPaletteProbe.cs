using SLForge.Fixture.GlowPaletteWire;
using SLForge.SDK.Plugin;

namespace SLForge.Fixtures.GlowPalette;

public sealed class GlowPaletteProbe : Plugin
{
    // Prefabs.cs:192-200 on the owner's source snapshot. Unity's value type is
    // represented by four float fields to run just this logic without Unity.
    private struct Color
    {
        public float r, g, b, a;
    }

    private static Color ToGlowColorReference(Color color)
    {
        if (color.r > 1f || color.g > 1f || color.b > 1f)
        {
            Color result = color;
            result.a = 0.1f;
            return result;
        }
        return color;
    }

    private sealed record Case(string Name, uint R, uint G, uint B, uint A);
    private static readonly Case[] Cases =
    [
        new("at-one", 0x3f800000, 0x3e800000, 0xc0000000, 0x80000000),
        new("below-one", 0x3f7fffff, 0x80000000, 0x00000000, 0x40000000),
        new("red-over", 0x3f800001, 0x80000000, 0xc0000000, 0x80000000),
        new("green-over", 0x80000000, 0x3f800001, 0xbf800000, 0x3fc00000),
        new("blue-over", 0x00000000, 0x3f800000, 0x3f800001, 0xbe800000),
        new("negatives", 0xc3000000, 0xbf800000, 0xbf000000, 0x00000000),
    ];

    private static float Float(uint bits) => BitConverter.Int32BitsToSingle(unchecked((int)bits));
    private static uint Bits(float value) => unchecked((uint)BitConverter.SingleToInt32Bits(value));
    private static string Format(float r, float g, float b, float a) =>
        $"{Bits(r):x8},{Bits(g):x8},{Bits(b):x8},{Bits(a):x8}";

    public override void OnEnabled()
    {
        var fingerprint = VisualPalette.WireSchemaFingerprint;
        var wrongHash = fingerprint[..^1] + (fingerprint[^1] == '0' ? '1' : '0');
        var rows = new List<string>();
        try
        {
            using var wrong = NegotiatedService.Bind("test.slforge.cosmetic.glow-color", 1, wrongHash);
            throw new InvalidOperationException("The wrong glow palette schema was accepted.");
        }
        catch (ServiceCallException error) when (error.Code == "schema_mismatch")
        {
            rows.Add(error.Code);
        }

        using var palette = Context.Services.Get<VisualPalette>();
        foreach (var sample in Cases)
        {
            var input = new Color { r = Float(sample.R), g = Float(sample.G), b = Float(sample.B), a = Float(sample.A) };
            var expected = ToGlowColorReference(input);
            var expectedBits = Format(expected.r, expected.g, expected.b, expected.a);
            // The generated ABI wrapper returns a completed task after one owner-thread call.
            var result = palette.ToGlowColor(new Rgba(input.r, input.g, input.b, input.a)).GetAwaiter().GetResult();
            var actualBits = Format(result.R, result.G, result.B, result.A);
            if (actualBits != expectedBits)
                throw new InvalidOperationException($"{sample.Name}: expected {expectedBits}, got {actualBits}");
            rows.Add($"{sample.Name}\t{Format(input.r, input.g, input.b, input.a)}\t{expectedBits}\t{actualBits}");
        }

        var data = DataDirectory ?? throw new InvalidOperationException("The glow palette probe must be scoped.");
        Directory.CreateDirectory(data);
        using var receipt = new StreamWriter(new FileStream(Path.Combine(data, "glow-palette.tsv"), FileMode.CreateNew));
        foreach (var row in rows)
            receipt.WriteLine(row);
    }

    public override void OnDisabled() { }
}
