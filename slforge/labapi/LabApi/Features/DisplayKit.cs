extern alias sdk;
using DisplayKit.Elements;
using DisplayKit.Enums;
using DisplayKit.Interfaces;
using LabApi.Features.Wrappers;
using sdk::SLForge.SDK.Features.Players;
using UnityEngine;
using UnityEngine.UIElements;
using Player = LabApi.Features.Wrappers.Player;

namespace LabApi.Features.Extensions.DisplayKit;

public static class DisplayCanvasExtensions
{
    public static DisplayCanvas CreateFullscreen() => DisplayCanvas.Create().FillContainer();
    public static DisplayCanvas CreateFullscreen(Color backgroundColor) => CreateFullscreen().WithBackground(backgroundColor);
    public static DisplayCanvas CreateWithSize(Length width, Length height) => DisplayCanvas.Create().WithSize(width, height);

    public static void Spawn(this DisplayCanvas canvas, Player player)
    {
        if (player.IsPlayer)
            canvas.Spawn(player.ReferenceHub);
    }

    public static bool Show(this DisplayCanvas canvas, Player player) => player.IsPlayer && canvas.Show(player.ReferenceHub);
    public static bool Hide(this DisplayCanvas canvas, Player player) => player.IsPlayer && canvas.Hide(player.ReferenceHub);
    public static bool SetVisibility(this DisplayCanvas canvas, Player player, bool visible) =>
        visible ? canvas.Show(player) : canvas.Hide(player);

    public static DisplayCanvas HideByDefault(this DisplayCanvas canvas)
    {
        canvas.DefaultVisibility = CanvasVisibility.Hidden;
        return canvas;
    }

    public static DisplayCanvas WithSortOrder(this DisplayCanvas canvas, int sortOrder)
    {
        canvas.SortOrder = sortOrder;
        return canvas;
    }
}

public static class DisplayElementExtensions
{
    public static DisplayText AddText(this DisplayElement element, string content, FontType fontType) =>
        element.AddText(content).WithFont(fontType);
    public static DisplayText AddText(this DisplayElement element, string content, FontType fontType, Length fontSize) =>
        element.AddText(content).WithFont(fontSize, fontType);
    public static DisplayText AddText(this DisplayElement element, string content, Color color) =>
        element.AddText(content).WithTextColor(color);
    public static DisplayText AddText(this DisplayElement element, string content, Color color, FontType fontType) =>
        element.AddText(content).WithFont(color, fontType);
    public static DisplayText AddText(this DisplayElement element, string content, Color color, Length fontSize) =>
        element.AddText(content).WithTextColor(color).WithFontSize(fontSize);
    public static DisplayText AddText(this DisplayElement element, string content, Color color, Length fontSize, FontType fontType) =>
        element.AddText(content).WithFont(color, fontSize, fontType);

    public static DisplayText AddCenteredText(this DisplayElement element, string content = "") =>
        element.AddText(content).CenterText();
    public static DisplayText AddCenteredText(this DisplayElement element, string content, FontType fontType) =>
        element.AddText(content, fontType).CenterText();
    public static DisplayText AddCenteredText(this DisplayElement element, string content, FontType fontType, Length fontSize) =>
        element.AddText(content, fontType, fontSize).CenterText();
    public static DisplayText AddCenteredText(this DisplayElement element, string content, Color color) =>
        element.AddText(content, color).CenterText();
    public static DisplayText AddCenteredText(this DisplayElement element, string content, Color color, FontType fontType) =>
        element.AddText(content, color, fontType).CenterText();
    public static DisplayText AddCenteredText(this DisplayElement element, string content, Color color, Length fontSize) =>
        element.AddText(content, color, fontSize).CenterText();
    public static DisplayText AddCenteredText(this DisplayElement element, string content, Color color, Length fontSize, FontType fontType) =>
        element.AddText(content, color, fontSize, fontType).CenterText();

    public static DisplayElement AddElement(this DisplayElement element, Length width, Length height) =>
        element.AddElement().WithSize(width, height);
    public static DisplayElement AddElement(this DisplayElement element, Length width, Length height, Color backgroundColor) =>
        element.AddElement(width, height).WithBackground(backgroundColor);
    public static DisplayElement AddElement(this DisplayElement element, Color backgroundColor) =>
        element.AddElement().WithBackground(backgroundColor);
    public static DisplayElement AddFullSizeElement(this DisplayElement element) => element.AddElement().FillContainer();
    public static DisplayElement AddFullSizeElement(this DisplayElement element, Color backgroundColor) =>
        element.AddFullSizeElement().WithBackground(backgroundColor);
}

public static class ElementExtensions
{
    private static T With<T>(T element, params ReadOnlySpan<Style> styles) where T : IDisplayElement
    {
        foreach (Style style in styles)
            element.Node.Set(style);
        return element;
    }

    private static ScreenLength Of(Length length) => new(length.value, length.unit == LengthUnit.Percent);
    private static System.Numerics.Vector4 Of(Color color) => new(color.r, color.g, color.b, color.a);

    /// <summary>A color as <c>#RRGGBB</c> or <c>#RRGGBBAA</c>. Any other text leaves it as it is.</summary>
    private static bool TryParse(string htmlString, out Color color)
    {
        color = default;
        string hex = htmlString?.TrimStart('#') ?? string.Empty;
        if (hex.Length == 6)
            hex += "FF";
        if (hex.Length != 8 || !uint.TryParse(hex, System.Globalization.NumberStyles.HexNumber, null, out uint rgba))
            return false;
        color = new Color((rgba >> 24) / 255f, (rgba >> 16 & 255) / 255f, (rgba >> 8 & 255) / 255f, (rgba & 255) / 255f);
        return true;
    }


    // Position
    public static T PositionAbsolute<T>(this T element) where T : IDisplayElement =>
        With(element, Style.Choice(StyleProperty.Position, (int)Position.Absolute));
    public static T PositionRelative<T>(this T element) where T : IDisplayElement =>
        With(element, Style.Choice(StyleProperty.Position, (int)Position.Relative));
    public static T WithTop<T>(this T element, Length top) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.Top, Of(top)));
    public static T WithRight<T>(this T element, Length right) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.Right, Of(right)));
    public static T WithBottom<T>(this T element, Length bottom) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.Bottom, Of(bottom)));
    public static T WithLeft<T>(this T element, Length left) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.Left, Of(left)));
    public static T PlaceTopLeft<T>(this T element, Length top, Length left) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.Top, Of(top)), Style.Of(StyleProperty.Left, Of(left)));
    public static T PlaceTopRight<T>(this T element, Length top, Length right) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.Top, Of(top)), Style.Of(StyleProperty.Right, Of(right)));
    public static T PlaceBottomRight<T>(this T element, Length bottom, Length right) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.Bottom, Of(bottom)), Style.Of(StyleProperty.Right, Of(right)));
    public static T PlaceBottomLeft<T>(this T element, Length bottom, Length left) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.Bottom, Of(bottom)), Style.Of(StyleProperty.Left, Of(left)));
    public static T PositionAbsoluteCenter<T>(this T element) where T : IDisplayElement =>
        element.PositionAbsolute().PlaceTopLeft(Length.Percent(50), Length.Percent(50))
            .Translate(Length.Percent(-50), Length.Percent(-50));

    // Size
    public static T WithWidth<T>(this T element, Length width) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.Width, Of(width)));
    public static T WithWidthRatio<T>(this T element, float ratio) where T : IDisplayElement =>
        element.WithWidth(Length.Percent(ratio * 100));
    public static T WithHeight<T>(this T element, Length height) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.Height, Of(height)));
    public static T WithHeightRatio<T>(this T element, float ratio) where T : IDisplayElement =>
        element.WithHeight(Length.Percent(ratio * 100));
    public static T WithSize<T>(this T element, Length width, Length height) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.Width, Of(width)), Style.Of(StyleProperty.Height, Of(height)));
    public static T WithMinWidth<T>(this T element, Length minWidth) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.MinWidth, Of(minWidth)));
    public static T WithMaxWidth<T>(this T element, Length maxWidth) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.MaxWidth, Of(maxWidth)));
    public static T WithMinHeight<T>(this T element, Length minHeight) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.MinHeight, Of(minHeight)));
    public static T WithMaxHeight<T>(this T element, Length maxHeight) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.MaxHeight, Of(maxHeight)));
    public static T WithWidthConstraints<T>(this T element, Length minWidth, Length maxWidth) where T : IDisplayElement =>
        element.WithMinWidth(minWidth).WithMaxWidth(maxWidth);
    public static T WithHeightConstraints<T>(this T element, Length minHeight, Length maxHeight) where T : IDisplayElement =>
        element.WithMinHeight(minHeight).WithMaxHeight(maxHeight);
    public static T WithSizeConstraints<T>(this T element, Length minWidth, Length maxWidth, Length minHeight, Length maxHeight) where T : IDisplayElement =>
        element.WithWidthConstraints(minWidth, maxWidth).WithHeightConstraints(minHeight, maxHeight);

    // Spacing
    public static T WithMargin<T>(this T element, Length uniform) where T : IDisplayElement =>
        element.WithMargin(uniform, uniform, uniform, uniform);
    public static T WithMargin<T>(this T element, Length topAndBottom, Length leftAndRight) where T : IDisplayElement =>
        element.WithMargin(topAndBottom, leftAndRight, topAndBottom, leftAndRight);
    public static T WithMargin<T>(this T element, Length top, Length leftAndRight, Length bottom) where T : IDisplayElement =>
        element.WithMargin(top, leftAndRight, bottom, leftAndRight);
    public static T WithMargin<T>(this T element, Length top, Length right, Length bottom, Length left) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.MarginTop, Of(top)),
            Style.Of(StyleProperty.MarginRight, Of(right)),
            Style.Of(StyleProperty.MarginBottom, Of(bottom)),
            Style.Of(StyleProperty.MarginLeft, Of(left)));
    public static T WithMarginTop<T>(this T element, Length top) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.MarginTop, Of(top)));
    public static T WithMarginRight<T>(this T element, Length right) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.MarginRight, Of(right)));
    public static T WithMarginBottom<T>(this T element, Length bottom) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.MarginBottom, Of(bottom)));
    public static T WithMarginLeft<T>(this T element, Length left) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.MarginLeft, Of(left)));
    public static T WithPadding<T>(this T element, Length uniform) where T : IDisplayElement =>
        element.WithPadding(uniform, uniform, uniform, uniform);
    public static T WithPadding<T>(this T element, Length topAndBottom, Length leftAndRight) where T : IDisplayElement =>
        element.WithPadding(topAndBottom, leftAndRight, topAndBottom, leftAndRight);
    public static T WithPadding<T>(this T element, Length top, Length leftAndRight, Length bottom) where T : IDisplayElement =>
        element.WithPadding(top, leftAndRight, bottom, leftAndRight);
    public static T WithPadding<T>(this T element, Length top, Length right, Length bottom, Length left) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.PaddingTop, Of(top)),
            Style.Of(StyleProperty.PaddingRight, Of(right)),
            Style.Of(StyleProperty.PaddingBottom, Of(bottom)),
            Style.Of(StyleProperty.PaddingLeft, Of(left)));
    public static T WithPaddingTop<T>(this T element, Length top) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.PaddingTop, Of(top)));
    public static T WithPaddingRight<T>(this T element, Length right) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.PaddingRight, Of(right)));
    public static T WithPaddingBottom<T>(this T element, Length bottom) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.PaddingBottom, Of(bottom)));
    public static T WithPaddingLeft<T>(this T element, Length left) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.PaddingLeft, Of(left)));

    // Flex and alignment
    public static T WithFlexBasis<T>(this T element, Length basis) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.FlexBasis, Of(basis)));
    public static T WithFlexShrink<T>(this T element, float shrink) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.FlexShrink, shrink));
    public static T WithFlexGrow<T>(this T element, float grow) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.FlexGrow, grow));
    public static T WithFlexDirection<T>(this T element, FlexDirection direction) where T : IDisplayElement =>
        With(element, Style.Choice(StyleProperty.FlexDirection, (int)direction));
    public static T FlexRow<T>(this T element) where T : IDisplayElement =>
        element.WithFlexDirection(FlexDirection.Row);
    public static T FlexRowReverse<T>(this T element) where T : IDisplayElement =>
        element.WithFlexDirection(FlexDirection.RowReverse);
    public static T FlexColumn<T>(this T element) where T : IDisplayElement =>
        element.WithFlexDirection(FlexDirection.Column);
    public static T FlexColumnReverse<T>(this T element) where T : IDisplayElement =>
        element.WithFlexDirection(FlexDirection.ColumnReverse);
    public static T WithFlexWrap<T>(this T element, Wrap wrap = Wrap.Wrap) where T : IDisplayElement =>
        With(element, Style.Choice(StyleProperty.FlexWrap, (int)wrap));
    public static T FillContainer<T>(this T element) where T : IDisplayElement =>
        element.WithFlexShrink(0).WithFlexGrow(1);
    public static T JustifyContent<T>(this T element, Justify justify) where T : IDisplayElement =>
        With(element, Style.Choice(StyleProperty.JustifyContent, (int)justify));
    public static T JustifyContentCenter<T>(this T element) where T : IDisplayElement =>
        element.JustifyContent(Justify.Center);
    public static T AlignItems<T>(this T element, Align align) where T : IDisplayElement =>
        With(element, Style.Choice(StyleProperty.AlignItems, (int)align));
    public static T AlignContent<T>(this T element, Align align) where T : IDisplayElement =>
        With(element, Style.Choice(StyleProperty.AlignContent, (int)align));
    public static T AlignSelf<T>(this T element, Align align) where T : IDisplayElement =>
        With(element, Style.Choice(StyleProperty.AlignSelf, (int)align));
    public static T AlignItemsCenter<T>(this T element) where T : IDisplayElement =>
        element.AlignItems(Align.Center);
    public static T CenterChildren<T>(this T element) where T : IDisplayElement =>
        element.JustifyContentCenter().AlignItemsCenter();

    // Display
    public static T WithOpacity<T>(this T element, float opacity) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.Opacity, opacity));
    public static T WithDisplayStyle<T>(this T element, DisplayStyle display) where T : IDisplayElement =>
        With(element, Style.Choice(StyleProperty.Display, (int)display));
    public static T WithDisplayStyle<T>(this T element, bool flex) where T : IDisplayElement =>
        element.WithDisplayStyle(flex ? DisplayStyle.Flex : DisplayStyle.None);
    public static T IncludeInLayout<T>(this T element) where T : IDisplayElement =>
        element.WithDisplayStyle(DisplayStyle.Flex);
    public static T ExcludeFromLayout<T>(this T element) where T : IDisplayElement =>
        element.WithDisplayStyle(DisplayStyle.None);
    public static T WithVisibility<T>(this T element, Visibility visibility) where T : IDisplayElement =>
        With(element, Style.Choice(StyleProperty.Visibility, (int)visibility));
    public static T WithVisibility<T>(this T element, bool visible) where T : IDisplayElement =>
        element.WithVisibility(visible ? Visibility.Visible : Visibility.Hidden);
    public static T Show<T>(this T element) where T : IDisplayElement =>
        element.WithVisibility(Visibility.Visible);
    public static T Hide<T>(this T element) where T : IDisplayElement =>
        element.WithVisibility(Visibility.Hidden);
    public static T WithOverflow<T>(this T element, Overflow overflow) where T : IDisplayElement =>
        With(element, Style.Choice(StyleProperty.Overflow, (int)overflow));
    public static T HideOverflow<T>(this T element) where T : IDisplayElement =>
        element.WithOverflow(Overflow.Hidden);

    // Background and border
    public static T WithBackground<T>(this T element, Color color) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.BackgroundColor, Of(color)));
    public static T WithBackground<T>(this T element, string htmlString) where T : IDisplayElement =>
        TryParse(htmlString, out Color color) ? element.WithBackground(color) : element;
    public static T WithBorderColor<T>(this T element, Color uniformColor) where T : IDisplayElement =>
        element.WithBorderColor(uniformColor, uniformColor, uniformColor, uniformColor);
    public static T WithBorderColor<T>(this T element, string htmlString) where T : IDisplayElement =>
        TryParse(htmlString, out Color color) ? element.WithBorderColor(color) : element;
    public static T WithBorderColor<T>(this T element, Color topAndBottom, Color leftAndRight) where T : IDisplayElement =>
        element.WithBorderColor(topAndBottom, leftAndRight, topAndBottom, leftAndRight);
    public static T WithBorderColor<T>(this T element, Color top, Color leftAndRight, Color bottom) where T : IDisplayElement =>
        element.WithBorderColor(top, leftAndRight, bottom, leftAndRight);
    public static T WithBorderColor<T>(this T element, Color top, Color right, Color bottom, Color left) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.BorderTopColor, Of(top)),
            Style.Of(StyleProperty.BorderRightColor, Of(right)),
            Style.Of(StyleProperty.BorderBottomColor, Of(bottom)),
            Style.Of(StyleProperty.BorderLeftColor, Of(left)));
    public static T WithBorderWidth<T>(this T element, float uniformWidth) where T : IDisplayElement =>
        element.WithBorderWidth(uniformWidth, uniformWidth, uniformWidth, uniformWidth);
    public static T WithBorderWidth<T>(this T element, float topAndBottom, float leftAndRight) where T : IDisplayElement =>
        element.WithBorderWidth(topAndBottom, leftAndRight, topAndBottom, leftAndRight);
    public static T WithBorderWidth<T>(this T element, float top, float leftAndRight, float bottom) where T : IDisplayElement =>
        element.WithBorderWidth(top, leftAndRight, bottom, leftAndRight);
    public static T WithBorderWidth<T>(this T element, float top, float right, float bottom, float left) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.BorderTop, top),
            Style.Of(StyleProperty.BorderRight, right),
            Style.Of(StyleProperty.BorderBottom, bottom),
            Style.Of(StyleProperty.BorderLeft, left));
    public static T WithBorderRadius<T>(this T element, Length uniform) where T : IDisplayElement =>
        element.WithBorderRadius(uniform, uniform, uniform, uniform);
    public static T WithBorderRadius<T>(this T element, Length topLeftAndBottomRight, Length topRightAndBottomLeft) where T : IDisplayElement =>
        element.WithBorderRadius(topLeftAndBottomRight, topRightAndBottomLeft, topLeftAndBottomRight, topRightAndBottomLeft);
    public static T WithBorderRadius<T>(this T element, Length topLeft, Length topRightAndBottomLeft, Length bottomRight) where T : IDisplayElement =>
        element.WithBorderRadius(topLeft, topRightAndBottomLeft, bottomRight, topRightAndBottomLeft);
    public static T WithBorderRadius<T>(this T element, Length topLeft, Length topRight, Length bottomRight, Length bottomLeft) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.RadiusTopLeft, Of(topLeft)),
            Style.Of(StyleProperty.RadiusTopRight, Of(topRight)),
            Style.Of(StyleProperty.RadiusBottomRight, Of(bottomRight)),
            Style.Of(StyleProperty.RadiusBottomLeft, Of(bottomLeft)));
    public static T WithBorder<T>(this T element, float uniformWidth, Color uniformColor) where T : IDisplayElement =>
        element.WithBorderWidth(uniformWidth).WithBorderColor(uniformColor);
    public static T WithBorder<T>(this T element, float uniformWidth, string htmlString) where T : IDisplayElement =>
        element.WithBorderWidth(uniformWidth).WithBorderColor(htmlString);
    public static T WithBorderTop<T>(this T element, float width, Color color) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.BorderTop, width), Style.Of(StyleProperty.BorderTopColor, Of(color)));
    public static T WithBorderRight<T>(this T element, float width, Color color) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.BorderRight, width), Style.Of(StyleProperty.BorderRightColor, Of(color)));
    public static T WithBorderBottom<T>(this T element, float width, Color color) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.BorderBottom, width), Style.Of(StyleProperty.BorderBottomColor, Of(color)));
    public static T WithBorderLeft<T>(this T element, float width, Color color) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.BorderLeft, width), Style.Of(StyleProperty.BorderLeftColor, Of(color)));

    // Text
    public static T WithFont<T>(this T element, FontType font) where T : IDisplayElement =>
        With(element, Style.Choice(StyleProperty.Font, (int)font));
    public static T WithFont<T>(this T element, Length size, FontType font) where T : IDisplayElement =>
        element.WithFontSize(size).WithFont(font);
    public static T WithFont<T>(this T element, Color color, FontType font) where T : IDisplayElement =>
        element.WithTextColor(color).WithFont(font);
    public static T WithFont<T>(this T element, Color color, Length size, FontType font) where T : IDisplayElement =>
        element.WithTextColor(color).WithFontSize(size).WithFont(font);
    public static T WithTextAlign<T>(this T element, TextAnchor anchor) where T : IDisplayElement =>
        With(element, Style.Choice(StyleProperty.TextAlign, (int)anchor));
    public static T CenterText<T>(this T element) where T : IDisplayElement =>
        element.WithTextAlign(TextAnchor.MiddleCenter);
    public static T WithTextWrap<T>(this T element, WhiteSpace whiteSpace) where T : IDisplayElement =>
        With(element, Style.Choice(StyleProperty.WhiteSpace, (int)whiteSpace));
    public static T WithTextOverflow<T>(this T element, TextOverflow overflow) where T : IDisplayElement =>
        With(element, Style.Choice(StyleProperty.TextOverflow, (int)overflow));
    public static T WithFontSize<T>(this T element, Length size) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.FontSize, Of(size)));
    public static T WithLetterSpacing<T>(this T element, Length spacing) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.LetterSpacing, Of(spacing)));
    public static T WithWordSpacing<T>(this T element, Length spacing) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.WordSpacing, Of(spacing)));
    public static T WithParagraphSpacing<T>(this T element, Length spacing) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.ParagraphSpacing, Of(spacing)));
    public static T WithTextColor<T>(this T element, Color color) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.TextColor, Of(color)));
    public static T WithTextColor<T>(this T element, string htmlString) where T : IDisplayElement =>
        TryParse(htmlString, out Color color) ? element.WithTextColor(color) : element;
    public static T WithTextOutlineWidth<T>(this T element, float width) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.OutlineWidth, width));
    public static T WithTextOutlineColor<T>(this T element, Color color) where T : IDisplayElement =>
        With(element, Style.Of(StyleProperty.OutlineColor, Of(color)));
    public static T WithTextOutlineColor<T>(this T element, string htmlString) where T : IDisplayElement =>
        TryParse(htmlString, out Color color) ? element.WithTextOutlineColor(color) : element;
    public static T WithTextOutline<T>(this T element, float width, Color color) where T : IDisplayElement =>
        element.WithTextOutlineWidth(width).WithTextOutlineColor(color);
    public static T WithTextOutline<T>(this T element, float width, string htmlString) where T : IDisplayElement =>
        element.WithTextOutlineWidth(width).WithTextOutlineColor(htmlString);
    public static T WithTextShadow<T>(this T element, Color color, Vector2 offsetVector, float blurRadius) where T : IDisplayElement =>
        With(element, Style.TextShadow(Of(color), blurRadius, new(offsetVector.x, offsetVector.y)));

    // Transform
    public static T Translate<T>(this T element, Length x, Length y) where T : IDisplayElement =>
        With(element, Style.Translate(Of(x), Of(y)));
    public static T WithTransformOrigin<T>(this T element, Length x, Length y) where T : IDisplayElement =>
        With(element, Style.TransformOrigin(Of(x), Of(y)));
    public static T Scale<T>(this T element, float scalar) where T : IDisplayElement =>
        With(element, Style.Scale(scalar, scalar));
    public static T Scale<T>(this T element, float x, float y, float z = 1) where T : IDisplayElement =>
        With(element, Style.Scale(x, y));
    public static T Scale<T>(this T element, Vector3 scale) where T : IDisplayElement =>
        With(element, Style.Scale(scale.x, scale.y));
}
