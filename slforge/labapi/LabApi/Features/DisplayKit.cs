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
}

public static class ElementExtensions
{
    private static T With<T>(T element, Action<ElementPlace> change) where T : IDisplayElement
    {
        change(element.Place);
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
}
