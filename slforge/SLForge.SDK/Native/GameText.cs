using System.Text;

namespace SLForge.SDK.Native;

/// <summary>Strict UTF-8 shared by game calls. Limits count bytes, not UTF-16 code units.</summary>
internal static class GameText
{
    internal const int MaxCustomStateBytes = 16384;
    internal const int MaxCustomIdBytes = 128;

    // Share the stateless codec, never an incremental Encoder or Decoder.
    private static readonly UTF8Encoding StrictUtf8 = new(false, true);

    internal static byte[] Encode(string value) => StrictUtf8.GetBytes(value);

    internal static byte[] Encode(string value, int byteLimit, string parameterName)
    {
        byte[] bytes = Encode(value);
        if (bytes.Length > byteLimit)
        {
            throw new ArgumentOutOfRangeException(parameterName);
        }

        return bytes;
    }

    internal static string Decode(byte[] bytes, int written)
    {
        GameInterop.ValidateCount(written, bytes.Length);
        return StrictUtf8.GetString(bytes, 0, written);
    }
}
