namespace SLForge.SDK.Features.Players;

/// <summary>What <see cref="Style"/> changes. The names are those of Unity's UI Toolkit.</summary>
public enum StyleProperty : byte
{
    Top = 0, Right = 1, Bottom = 2, Left = 3,
    Width = 4, Height = 5, MinWidth = 6, MinHeight = 7, MaxWidth = 8, MaxHeight = 9,
    MarginTop = 10, MarginRight = 11, MarginBottom = 12, MarginLeft = 13,
    PaddingTop = 14, PaddingRight = 15, PaddingBottom = 16, PaddingLeft = 17,
    FontSize = 18, LetterSpacing = 19, WordSpacing = 20, ParagraphSpacing = 21,
    FlexBasis = 22,
    RadiusTopLeft = 23, RadiusTopRight = 24, RadiusBottomRight = 25, RadiusBottomLeft = 26,

    Opacity = 30, FlexShrink = 31, FlexGrow = 32,
    BorderTop = 33, BorderRight = 34, BorderBottom = 35, BorderLeft = 36,
    OutlineWidth = 37,

    BackgroundColor = 40,
    BorderTopColor = 41, BorderRightColor = 42, BorderBottomColor = 43, BorderLeftColor = 44,
    TextColor = 45, OutlineColor = 46,

    Position = 50, Display = 51, Visibility = 52, Overflow = 53,
    FlexDirection = 54, FlexWrap = 55,
    AlignItems = 56, JustifyContent = 57, AlignSelf = 58, AlignContent = 59,
    FontStyle = 60, TextAlign = 61, WhiteSpace = 62, TextOverflow = 63, Font = 64,

    Translate = 70, TransformOrigin = 71, Scale = 72, Rotate = 73, TextShadow = 74,
}

/// <summary>One style of an element on a <see cref="Screen"/>.</summary>
public readonly record struct Style
{
    private readonly float a, b, c, d, e, f, g;

    private Style(StyleProperty property, float a, float b = 0, float c = 0, float d = 0, float e = 0, float f = 0, float g = 0)
    {
        Property = property;
        (this.a, this.b, this.c, this.d, this.e, this.f, this.g) = (a, b, c, d, e, f, g);
    }

    public StyleProperty Property { get; }

    /// <summary>For the properties up to <see cref="StyleProperty.RadiusBottomLeft"/>.</summary>
    public static Style Of(StyleProperty property, ScreenLength length) => new(property, length.Value, Unit(length));
    /// <summary>For those from <see cref="StyleProperty.Opacity"/> to <see cref="StyleProperty.OutlineWidth"/>.</summary>
    public static Style Of(StyleProperty property, float number) => new(property, number);
    /// <summary>For the colors: red, green, blue and alpha from 0 to 1.</summary>
    public static Style Of(StyleProperty property, System.Numerics.Vector4 color) => new(property, color.X, color.Y, color.Z, color.W);
    /// <summary>For those from <see cref="StyleProperty.Position"/> to <see cref="StyleProperty.Font"/>: the number of the value in Unity's enum.</summary>
    public static Style Choice(StyleProperty property, int value) => new(property, value);
    public static Style Translate(ScreenLength x, ScreenLength y) => new(StyleProperty.Translate, x.Value, Unit(x), y.Value, Unit(y));
    public static Style TransformOrigin(ScreenLength x, ScreenLength y) => new(StyleProperty.TransformOrigin, x.Value, Unit(x), y.Value, Unit(y));
    public static Style Scale(float x, float y) => new(StyleProperty.Scale, x, y);
    public static Style Rotate(float degrees) => new(StyleProperty.Rotate, degrees);
    public static Style TextShadow(System.Numerics.Vector4 color, float blur, System.Numerics.Vector2 offset) =>
        new(StyleProperty.TextShadow, color.X, color.Y, color.Z, color.W, blur, offset.X, offset.Y);

    private static float Unit(ScreenLength length) => length.IsPercent ? 1 : 0;

    internal const int WireLength = 8;
    internal void Write(Span<float> wire) => ((ReadOnlySpan<float>)[(float)Property, a, b, c, d, e, f, g]).CopyTo(wire);
}

/// <summary>A screen of boxes and texts that one player sees. It ends with the player's connection; a
/// plugin that unloads has to close its screens.</summary>
/// <remarks>Everything has to be added before <see cref="TryShow"/>. Styles and texts may change later.</remarks>
public readonly struct Screen
{
    private const int MostStyles = 64;
    private readonly EntityHandle player;

    internal Screen(EntityHandle player, int id) => (this.player, Root) = (player, id);

    /// <summary>The element that holds all others.</summary>
    public int Root { get; }

    public bool TryAddBox(int parent, out int element) => SlForgeGame.ScreenAdd(player, Root, parent, null, out element);
    public bool TryAddText(int parent, string text, out int element) => SlForgeGame.ScreenAdd(player, Root, parent, text, out element);
    public bool TrySetText(int element, string text) => SlForgeGame.ScreenText(player, Root, element, text);

    public bool TrySetStyles(int element, params ReadOnlySpan<Style> styles)
    {
        if (styles.Length is 0 or > MostStyles)
            return styles.Length == 0;
        Span<float> wire = stackalloc float[styles.Length * Style.WireLength];
        for (int i = 0; i < styles.Length; i++)
            styles[i].Write(wire[(i * Style.WireLength)..]);
        return SlForgeGame.ScreenStyle(player, Root, element, wire, styles.Length);
    }

    public bool TryShow() => SlForgeGame.ScreenShow(player, Root);
    public bool TryClose() => SlForgeGame.ScreenClose(player, Root);
}
