// Generates reference vectors for the Rust port of System.Random (crates/sl-mapgen).
// Seeded System.Random in .NET 8 uses the legacy (Net5CompatSeedImpl) subtractive generator,
// which is the same algorithm as the mscorlib shipped with the game.
//
// Usage: random-vectors <output.json>

using System.Text.Json;

int[] seeds = [0, 1, 2, 7, 42, 1337, 12345, 999_999, 161_803_398, int.MaxValue, -1, -12345, int.MinValue, int.MinValue + 1];
var cases = seeds.Select(seed =>
{
    var rng = new Random(seed);
    return new
    {
        seed,
        next = Enumerable.Range(0, 64).Select(_ => rng.Next()).ToArray(),
        next_max = new[] { 1, 2, 3, 10, 100, 1000, int.MaxValue }.Select(m => new[] { m, rng.Next(m) }).ToArray(),
        next_range = new[] { (0, 1), (-50, 50), (5, 6), (-1000, -10), (int.MinValue, int.MaxValue), (-2, int.MaxValue), (int.MinValue, 0) }
            .Select(r => new long[] { r.Item1, r.Item2, rng.Next(r.Item1, r.Item2) }).ToArray(),
        next_double_bits = Enumerable.Range(0, 8).Select(_ => BitConverter.DoubleToInt64Bits(rng.NextDouble()).ToString()).ToArray(),
        bytes = Convert.ToHexString(Fill(rng, 16)),
        after = rng.Next(),
    };
}).ToArray();

File.WriteAllText(args[0], JsonSerializer.Serialize(new { generator = "dotnet " + Environment.Version, cases }, new JsonSerializerOptions { WriteIndented = false }));
Console.WriteLine($"wrote {cases.Length} cases to {args[0]}");

static byte[] Fill(Random rng, int n) { var b = new byte[n]; rng.NextBytes(b); return b; }
