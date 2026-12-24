using DisplayKit.Elements;
using DisplayKit.Enums;
using DisplayKit.Interfaces;
using UnityEngine;
using UnityEngine.UIElements;

namespace LabApi.Features.Extensions.DisplayKit;

public static class DisplayCanvasExtensions
{
    /// <summary>Every canvas of the bridge fills the screen.</summary>
    public static DisplayCanvas CreateFullscreen() => DisplayCanvas.Create();
}

public static class DisplayElementExtensions
{
    public static DisplayText AddText(this DisplayElement element, string content, FontType fontType)
    {
        if (element is not DisplayCanvas canvas)
            throw new NotSupportedException("The bridge has texts straight on a canvas only");
        DisplayText text = new(canvas, content);
        ((IDisplayElement)text).Place.Font = fontType;
        return text;
    }

    public static DisplayText AddCenteredText(this DisplayElement element, string content, FontType fontType) =>
        element.AddText(content, fontType).WithTextAlign(TextAnchor.MiddleCenter);
}

public static class ElementExtensions
{
    private static T With<T>(T element, Action<ElementPlace> change) where T : IDisplayElement
    {
        change(element.Place);
        if (element.Place.Text is { } text)
            text.IsChanged = true;
        return element;
    }

    /// <summary>Every text of the bridge stands on its own already.</summary>
    public static T PositionAbsolute<T>(this T element) where T : IDisplayElement => element;
    public static T WithTop<T>(this T element, Length top) where T : IDisplayElement => With(element, place => place.Top = top);
    public static T WithRight<T>(this T element, Length right) where T : IDisplayElement => With(element, place => place.Right = right);
    public static T WithBottom<T>(this T element, Length bottom) where T : IDisplayElement => With(element, place => place.Bottom = bottom);
    public static T WithLeft<T>(this T element, Length left) where T : IDisplayElement => With(element, place => place.Left = left);
    public static T WithFontSize<T>(this T element, Length size) where T : IDisplayElement => With(element, place => place.FontSize = size);
    public static T WithTextAlign<T>(this T element, TextAnchor anchor) where T : IDisplayElement => With(element, place => place.Align = anchor);
    public static T Translate<T>(this T element, Length x, Length y) where T : IDisplayElement =>
        With(element, place => (place.MoveX, place.MoveY) = (x, y));
    public static T WithMarginLeft<T>(this T element, Length left) where T : IDisplayElement => With(element, place => place.MarginLeft = left);
    public static T Scale<T>(this T element, float scalar) where T : IDisplayElement => With(element, place => place.Scale = scalar);
    public static T WithVisibility<T>(this T element, bool visible) where T : IDisplayElement => With(element, place => place.IsHidden = !visible);

    /// <summary>A color as <c>#RRGGBB</c> or <c>#RRGGBBAA</c>. Any other text leaves it as it is.</summary>
    public static T WithTextColor<T>(this T element, string htmlString) where T : IDisplayElement
    {
        string hex = htmlString?.TrimStart('#') ?? string.Empty;
        if (hex.Length == 6)
            hex += "FF";
        if (hex.Length != 8 || !uint.TryParse(hex, System.Globalization.NumberStyles.HexNumber, null, out uint rgba))
            return element;
        System.Numerics.Vector4 color = new(rgba >> 24, rgba >> 16 & 255, rgba >> 8 & 255, rgba & 255);
        return With(element, place => place.Color = color / 255);
    }
}
