extern alias sdk;
using DisplayKit.Elements;
using DisplayKit.Enums;
using Mirror;
using sdk::SLForge.SDK.Features.Players;
using UnityEngine;
using UnityEngine.UIElements;

namespace DisplayKit.Enums
{
    public enum FontType : byte
    {
        Default, LiberationSans, RobotoRegular, RobotoItalic, RobotoBold, RobotoBoldItalic, RobotoLight, RobotoLightItalic,
        RobotoMedium, RobotoMediumItalic, RobotoThin, RobotoThinItalic, RobotoMonoRegular, RobotoMonoItalic, RobotoMonoBold,
        RobotoMonoBoldItalic, RobotoMonoLight, RobotoMonoLightItalic, RobotoMonoMedium, RobotoMonoMediumItalic,
        RobotoMonoThin, RobotoMonoThinItalic,
    }
}

namespace DisplayKit.Interfaces
{
    public interface IDisplayElement
    {
        internal ElementPlace Place { get; }
    }
}

namespace DisplayKit.Elements
{
    /// <summary>The part of an element's style that the server can place a text with.</summary>
    internal sealed class ElementPlace
    {
        public Length? Top, Right, Bottom, Left, MoveX, MoveY, FontSize;
        public TextAnchor? Align;
        public FontType Font;
        public Length? MarginLeft;
        public System.Numerics.Vector4? Color;
        public float? Scale;
        public bool IsHidden;
        /// <summary>The text to send again after a change.</summary>
        public DisplayText? Text;

        private static ScreenLength? Of(Length? length) =>
            length is { } given ? new ScreenLength(given.value, given.unit == LengthUnit.Percent) : null;

        public ScreenPlace ToScreen() => new()
        {
            Top = Of(Top), Right = Of(Right), Bottom = Of(Bottom), Left = Of(Left),
            MoveX = Of(MoveX), MoveY = Of(MoveY), FontSize = Of(FontSize),
            Anchor = (ScreenAnchor?)Align, Font = (byte)Font,
            MarginLeft = Of(MarginLeft), Color = Color, Scale = Scale,
        };
    }

    public abstract class Element<T> : Interfaces.IDisplayElement
        where T : VisualElement, new()
    {
        internal Element() { }

        ElementPlace Interfaces.IDisplayElement.Place { get; } = new();
    }

    public class DisplayElement : Element<VisualElement>
    {
        internal DisplayElement() { }
    }

    /// <summary>A screen of texts. Texts are the only elements, straight on the canvas, and players are added one by one.</summary>
    public class DisplayCanvas : DisplayElement
    {
        private static readonly HashSet<DisplayCanvas> Spawned = [];

        internal DisplayCanvas() { }

        internal List<ReferenceHub> Viewers { get; } = [];
        internal List<DisplayText> Texts { get; } = [];

        public event Action<NetworkConnectionToClient>? OnPlayerCanvasConstructed;

        public static DisplayCanvas Create() => new();

        public void Spawn(ReferenceHub hub)
        {
            if (Viewers.Contains(hub))
                return;
            Viewers.Add(hub);
            Spawned.Add(this);
            foreach (DisplayText text in Texts)
                text.Show(hub);
            // The server itself sends later changes once the client has built the canvas.
            OnPlayerCanvasConstructed?.Invoke(hub.connectionToClient);
        }

        public void Destroy()
        {
            foreach (DisplayText text in Texts)
                text.Hide();
            Viewers.Clear();
            Spawned.Remove(this);
            OnPlayerCanvasConstructed = null;
        }

        /// <summary>A player left: the server has removed their texts already.</summary>
        internal static void Forget(ReferenceHub hub)
        {
            foreach (DisplayCanvas canvas in Spawned.ToArray())
            {
                canvas.Viewers.Remove(hub);
                foreach (DisplayText text in canvas.Texts)
                    text.Forget(hub);
                if (canvas.Viewers.Count == 0)
                    Spawned.Remove(canvas);
            }
        }

        /// <summary>Sends what plugins changed, once a frame.</summary>
        internal static void Flush()
        {
            foreach (DisplayCanvas canvas in Spawned)
                foreach (DisplayText text in canvas.Texts.Where(text => text.IsChanged))
                    text.Update();
        }

        internal static void DestroyAll()
        {
            foreach (DisplayCanvas canvas in Spawned.ToArray())
                canvas.Destroy();
        }
    }

    public class DisplayText : Element<Label>
    {
        private readonly Dictionary<ReferenceHub, ScreenText> _shown = [];
        private readonly DisplayCanvas _canvas;
        private string _content;

        internal DisplayText(DisplayCanvas canvas, string content)
        {
            (_canvas, _content) = (canvas, content);
            canvas.Texts.Add(this);
            ((Interfaces.IDisplayElement)this).Place.Text = this;
        }

        public string Content
        {
            get => _content;
            set
            {
                if (value == _content)
                    return;
                _content = value;
                IsChanged = true;
            }
        }

        internal bool IsChanged { get; set; }

        internal void Update()
        {
            IsChanged = false;
            foreach (ReferenceHub hub in _canvas.Viewers)
                Show(hub);
        }

        internal void Show(ReferenceHub hub)
        {
            ElementPlace place = ((Interfaces.IDisplayElement)this).Place;
            bool isShown = _shown.TryGetValue(hub, out ScreenText text);
            if (place.IsHidden || string.IsNullOrWhiteSpace(_content))
            {
                if (_shown.Remove(hub))
                    text.TryHide();
            }
            else if (isShown)
            {
                text.TryChange(_content, place.ToScreen());
            }
            else if (hub.Player.TryShowText(_content, place.ToScreen(), out ScreenText shown))
            {
                _shown.Add(hub, shown);
            }
        }

        internal void Hide()
        {
            foreach (ScreenText text in _shown.Values)
                text.TryHide();
            _shown.Clear();
        }

        internal void Forget(ReferenceHub hub) => _shown.Remove(hub);
    }
}
