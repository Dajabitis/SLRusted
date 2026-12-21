using System.Text;

namespace SLForge.Greenfield.Game;

internal static class WireText
{
    internal static readonly UTF8Encoding StrictUtf8 = new(
        encoderShouldEmitUTF8Identifier: false, throwOnInvalidBytes: true);
}
