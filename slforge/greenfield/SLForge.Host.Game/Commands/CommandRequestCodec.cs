using System.Buffers.Binary;
using System.Text;

namespace SLForge.Greenfield.Game;

internal static class CommandRequestCodec
{
    private static readonly UTF8Encoding StrictUtf8 = new(false, true);

    internal static string[] DecodeArgs(ReadOnlySpan<byte> bytes)
    {
        if (bytes.Length > 65_536) throw new ArgumentOutOfRangeException(nameof(bytes));
        var args = new List<string>();
        while (!bytes.IsEmpty)
        {
            if (args.Count == 512 || bytes.Length < sizeof(uint))
                throw new ArgumentException("Invalid command argument framing.", nameof(bytes));
            uint size = BinaryPrimitives.ReadUInt32LittleEndian(bytes);
            bytes = bytes[sizeof(uint)..];
            if (size > (uint)bytes.Length)
                throw new ArgumentException("Truncated command argument.", nameof(bytes));
            args.Add(StrictUtf8.GetString(bytes[..(int)size]));
            bytes = bytes[(int)size..];
        }
        return args.ToArray();
    }
}
