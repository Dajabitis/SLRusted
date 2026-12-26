extern alias sdk;
using DisplayKit.Elements;
using DisplayKit.Enums;
using DisplayKit.Interfaces;
using Mirror;
using sdk::SLForge.SDK.Features.Players;
using UnityEngine.UIElements;

namespace DisplayKit.Enums
{
    public enum CanvasVisibility { Hidden, Visible }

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
        internal ElementNode Node { get; }
    }
}

namespace DisplayKit.Elements
{
    /// <summary>An element as the bridge keeps it, and its number on the screen of each viewer.</summary>
    internal sealed class ElementNode(DisplayCanvas? canvas, string? text)
    {
        private readonly Dictionary<StyleProperty, Style> _styles = [];
        private readonly HashSet<StyleProperty> _changed = [];
        private readonly Dictionary<ReferenceHub, int> _numbers = [];
        private readonly List<ElementNode> _children = [];
        private bool _isTextChanged;

        /// <summary>Null for boxes and canvases.</summary>
        public string? Text { get; private set; } = text;

        public DisplayCanvas? Canvas { get; set; } = canvas;

        public void Add(ElementNode child) => _children.Add(child);

        public void Set(Style style)
        {
            if (_styles.TryGetValue(style.Property, out Style known) && known == style)
                return;
            _styles[style.Property] = style;
            _changed.Add(style.Property);
            Canvas!.Changed.Add(this);
        }

        public void Write(string content)
        {
            if (Text == content)
                return;
            Text = content;
            _isTextChanged = true;
            Canvas!.Changed.Add(this);
        }

        /// <summary>Puts the element and what it holds on a new screen.</summary>
        public bool Build(ReferenceHub hub, Screen screen, int number)
        {
            _numbers[hub] = number;
            bool isWhole = screen.TrySetStyles(number, [.. _styles.Values]);
            foreach (ElementNode child in _children)
            {
                bool isThere = child.Text is { } text
                    ? screen.TryAddText(number, text, out int added)
                    : screen.TryAddBox(number, out added);
                isWhole &= isThere && child.Build(hub, screen, added);
            }
            return isWhole;
        }

        public void Send(IReadOnlyDictionary<ReferenceHub, Screen> viewers)
        {
            Style[] styles = [.. _changed.Select(property => _styles[property])];
            foreach (var (hub, screen) in viewers)
            {
                // As in the game, what is added to a screen that someone sees already is not shown to them.
                if (!_numbers.TryGetValue(hub, out int number))
                    continue;
                screen.TrySetStyles(number, styles);
                if (_isTextChanged)
                    screen.TrySetText(number, Text!);
            }
            _changed.Clear();
            _isTextChanged = false;
        }

        public void Forget(ReferenceHub hub)
        {
            _numbers.Remove(hub);
            foreach (ElementNode child in _children)
                child.Forget(hub);
        }
    }

    public abstract class Element<T> : IDisplayElement
        where T : VisualElement, new()
    {
        private readonly ElementNode _node;

        internal Element(DisplayCanvas? canvas, string? text) => _node = new ElementNode(canvas, text);

        ElementNode IDisplayElement.Node => _node;

        public DisplayElement AddElement()
        {
            DisplayElement element = new(_node.Canvas);
            _node.Add(((IDisplayElement)element).Node);
            return element;
        }

        public DisplayText AddText(string text = "")
        {
            DisplayText element = new(_node.Canvas!, text);
            _node.Add(((IDisplayElement)element).Node);
            return element;
        }
    }

    public class DisplayElement : Element<VisualElement>
    {
        internal DisplayElement(DisplayCanvas? canvas) : base(canvas, null) { }
    }

    public class DisplayText : Element<Label>
    {
        internal DisplayText(DisplayCanvas canvas, string content) : base(canvas, content ?? string.Empty) { }

        public string Content
        {
            get => ((IDisplayElement)this).Node.Text!;
            set => ((IDisplayElement)this).Node.Write(value ?? string.Empty);
        }
    }

    /// <summary>A screen, which players are added to one by one.</summary>
    public class DisplayCanvas : DisplayElement
    {
        private static readonly HashSet<DisplayCanvas> Spawned = [];

        /// <summary>Those who have the canvas, and whether they are to see it.</summary>
        private readonly Dictionary<ReferenceHub, bool> _observers = [];
        /// <summary>Those who see it. For the others the server has no screen at all.</summary>
        private readonly Dictionary<ReferenceHub, Screen> _viewers = [];
        /// <summary>Those whose screen plugins have not been told about.</summary>
        private readonly List<ReferenceHub> _new = [];

        private DisplayCanvas() : base(null) => ((IDisplayElement)this).Node.Canvas = this;

        internal HashSet<ElementNode> Changed { get; } = [];

        /// <summary>Counts for players who get the canvas afterwards.</summary>
        public int? SortOrder { get; set; }

        /// <summary>For players who get the canvas afterwards.</summary>
        public CanvasVisibility DefaultVisibility { get; set; } = CanvasVisibility.Visible;

        /// <summary>Whoever joins gets it too.</summary>
        public bool IsGloballySpawned { get; private set; }

        public event Action<NetworkConnectionToClient>? OnPlayerCanvasConstructed;

        public static DisplayCanvas Create() => new();

        public void Spawn()
        {
            IsGloballySpawned = true;
            Spawned.Add(this);
            foreach (ReferenceHub hub in ReferenceHub.AllHubs)
                Spawn(hub);
        }

        public void Spawn(ReferenceHub hub) => ServerTurn.Do(() =>
        {
            // Dummies and the server have no screen.
            if (hub.Player.ConnectionId <= 0 || !_observers.TryAdd(hub, DefaultVisibility == CanvasVisibility.Visible))
                return;
            Spawned.Add(this);
            _new.Add(hub);
            Update(hub);
        });

        public void Show() => SetVisibility(true);
        public bool Show(ReferenceHub hub) => SetVisibility(hub, true);
        public void Hide() => SetVisibility(false);
        public bool Hide(ReferenceHub hub) => SetVisibility(hub, false);

        public void SetVisibility(bool visible)
        {
            foreach (ReferenceHub hub in _observers.Keys.ToArray())
                SetVisibility(hub, visible);
        }

        /// <summary>False for someone who does not have the canvas.</summary>
        internal bool SetVisibility(ReferenceHub hub, bool visible)
        {
            // Someone who is joining has a role before they have joined.
            if (IsGloballySpawned)
                Spawn(hub);
            if (!_observers.ContainsKey(hub))
                return false;
            ServerTurn.Do(() =>
            {
                if (!_observers.ContainsKey(hub))
                    return;
                _observers[hub] = visible;
                Update(hub);
            });
            return true;
        }

        /// <summary>Opens or closes the screen of someone who has the canvas.</summary>
        private void Update(ReferenceHub hub)
        {
            if (_observers[hub] == _viewers.ContainsKey(hub))
                return;
            if (_viewers.Remove(hub, out Screen shown))
            {
                shown.TryClose();
                ((IDisplayElement)this).Node.Forget(hub);
                return;
            }
            if (!hub.Player.TryOpenScreen(out Screen screen, SortOrder))
                return;
            if (!((IDisplayElement)this).Node.Build(hub, screen, screen.Root) || !screen.TryShow())
            {
                screen.TryClose();
                ((IDisplayElement)this).Node.Forget(hub);
                throw new InvalidOperationException($"The server refused a screen for player {hub.PlayerId}");
            }
            _viewers.Add(hub, screen);
        }

        public void Destroy()
        {
            OnPlayerCanvasConstructed = null;
            IsGloballySpawned = false;
            ServerTurn.Do(() =>
            {
                foreach (var (hub, screen) in _viewers)
                {
                    screen.TryClose();
                    ((IDisplayElement)this).Node.Forget(hub);
                }
                _observers.Clear();
                _viewers.Clear();
                _new.Clear();
                Spawned.Remove(this);
            });
        }

        /// <summary>A player joined. One who was here before could not have a screen yet.</summary>
        internal static void Welcome(ReferenceHub hub)
        {
            foreach (DisplayCanvas canvas in Spawned.ToArray())
            {
                if (canvas._observers.ContainsKey(hub))
                    canvas.Update(hub);
                else if (canvas.IsGloballySpawned)
                    canvas.Spawn(hub);
            }
        }

        /// <summary>A player left: the server has removed their screens already.</summary>
        internal static void Forget(ReferenceHub hub)
        {
            foreach (DisplayCanvas canvas in Spawned.ToArray())
            {
                if (!canvas._observers.Remove(hub))
                    continue;
                canvas._new.Remove(hub);
                if (canvas._viewers.Remove(hub))
                    ((IDisplayElement)canvas).Node.Forget(hub);
                if (canvas._observers.Count == 0 && !canvas.IsGloballySpawned)
                    Spawned.Remove(canvas);
            }
        }

        /// <summary>
        /// Once a frame: tells plugins whose canvas is there, and sends what they changed. The server itself
        /// keeps changes back until the client has built the canvas.
        /// </summary>
        internal static void Flush(Action<Exception> failed)
        {
            foreach (DisplayCanvas canvas in Spawned.ToArray())
            {
                foreach (ReferenceHub hub in canvas._new.ToArray())
                {
                    canvas._new.Remove(hub);
                    try { canvas.OnPlayerCanvasConstructed?.Invoke(hub.connectionToClient); }
                    catch (Exception e) { failed(e); }
                }
            }
            foreach (DisplayCanvas canvas in Spawned)
            {
                foreach (ElementNode changed in canvas.Changed)
                    changed.Send(canvas._viewers);
                canvas.Changed.Clear();
            }
        }

        internal static void DestroyAll()
        {
            foreach (DisplayCanvas canvas in Spawned.ToArray())
                canvas.Destroy();
        }
    }
}
