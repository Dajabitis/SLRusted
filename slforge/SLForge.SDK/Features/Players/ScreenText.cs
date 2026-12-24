namespace SLForge.SDK.Features.Players;

/// <summary>A length on the screen: pixels, or a percentage of the parent.</summary>
public readonly record struct ScreenLength(float Value, bool IsPercent)
{
    public static ScreenLength Pixels(float value) => new(value, false);
    public static ScreenLength Percent(float value) => new(value, true);
}

/// <summary>Where the lines of a text start, as in Unity's <c>TextAnchor</c>.</summary>
public enum ScreenAnchor
{
    UpperLeft, UpperCenter, UpperRight, MiddleLeft, MiddleCenter, MiddleRight, LowerLeft, LowerCenter, LowerRight,
}

/// <summary>Where a <see cref="ScreenText"/> stands. What is left null keeps the client's default.</summary>
public sealed record ScreenPlace
{
    public ScreenLength? Top { get; init; }
    public ScreenLength? Right { get; init; }
    public ScreenLength? Bottom { get; init; }
    public ScreenLength? Left { get; init; }
    /// <summary>Moves the text; percentages are of its own size. Needs both directions.</summary>
    public ScreenLength? MoveX { get; init; }
    public ScreenLength? MoveY { get; init; }
    public ScreenLength? FontSize { get; init; }
    public ScreenAnchor? Anchor { get; init; }
    /// <summary>The game's <c>DisplayKit.Enums.FontType</c>.</summary>
    public byte Font { get; init; }

    internal float[] ToWire()
    {
        var wire = new float[16];
        ScreenLength?[] lengths = [Top, Right, Bottom, Left, MoveX, MoveY, FontSize];
        for (int i = 0; i < lengths.Length; i++)
        {
            wire[2 * i] = lengths[i]?.Value ?? float.NaN;
            wire[2 * i + 1] = lengths[i] is { IsPercent: true } ? 1 : 0;
        }
        wire[14] = Anchor is { } anchor ? (float)anchor : float.NaN;
        wire[15] = Font;
        return wire;
    }
}

/// <summary>A text on one player's screen. It ends with the player's connection; a plugin that
/// unloads has to hide its texts.</summary>
public readonly struct ScreenText
{
    private readonly EntityHandle player;
    private readonly int id;

    internal ScreenText(EntityHandle player, int id) => (this.player, this.id) = (player, id);

    /// <summary>False when the text or the player is gone.</summary>
    public bool TryChange(string text) => SlForgeGame.PlayerChangeText(player, id, text);
    public bool TryHide() => SlForgeGame.PlayerHideText(player, id);
}
