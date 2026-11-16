//! `System.ConsoleColor` and the colour handling of `ServerConsole.PrintFormattedString`.

/// `System.ConsoleColor` with its .NET values. The value is the first byte of a
/// `TextOutputEntry`, which is how LocalAdmin tells text (below 16) from `OutputCodes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum ConsoleColor {
    Black = 0,
    DarkBlue = 1,
    DarkGreen = 2,
    DarkCyan = 3,
    DarkRed = 4,
    DarkMagenta = 5,
    DarkYellow = 6,
    /// The default colour of `ServerConsole.AddLog`.
    #[default]
    Gray = 7,
    DarkGray = 8,
    Blue = 9,
    Green = 10,
    Cyan = 11,
    Red = 12,
    Magenta = 13,
    Yellow = 14,
    White = 15,
}

impl ConsoleColor {
    /// Every member in value order (`EnumUtils<ConsoleColor>.Values`).
    pub const ALL: [ConsoleColor; 16] = [
        ConsoleColor::Black,
        ConsoleColor::DarkBlue,
        ConsoleColor::DarkGreen,
        ConsoleColor::DarkCyan,
        ConsoleColor::DarkRed,
        ConsoleColor::DarkMagenta,
        ConsoleColor::DarkYellow,
        ConsoleColor::Gray,
        ConsoleColor::DarkGray,
        ConsoleColor::Blue,
        ConsoleColor::Green,
        ConsoleColor::Cyan,
        ConsoleColor::Red,
        ConsoleColor::Magenta,
        ConsoleColor::Yellow,
        ConsoleColor::White,
    ];

    pub fn from_u8(value: u8) -> Option<Self> {
        Self::ALL.get(usize::from(value)).copied()
    }

    /// The .NET member name.
    pub fn name(self) -> &'static str {
        match self {
            ConsoleColor::Black => "Black",
            ConsoleColor::DarkBlue => "DarkBlue",
            ConsoleColor::DarkGreen => "DarkGreen",
            ConsoleColor::DarkCyan => "DarkCyan",
            ConsoleColor::DarkRed => "DarkRed",
            ConsoleColor::DarkMagenta => "DarkMagenta",
            ConsoleColor::DarkYellow => "DarkYellow",
            ConsoleColor::Gray => "Gray",
            ConsoleColor::DarkGray => "DarkGray",
            ConsoleColor::Blue => "Blue",
            ConsoleColor::Green => "Green",
            ConsoleColor::Cyan => "Cyan",
            ConsoleColor::Red => "Red",
            ConsoleColor::Magenta => "Magenta",
            ConsoleColor::Yellow => "Yellow",
            ConsoleColor::White => "White",
        }
    }

    /// `Enum.TryParse<ConsoleColor>(text, ignoreCase: true)` for a single member name or a
    /// defined numeric value. Comma-separated member lists are not accepted.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if let Ok(value) = text.parse::<u8>() {
            return Self::from_u8(value);
        }
        Self::ALL
            .into_iter()
            .find(|c| c.name().eq_ignore_ascii_case(text))
    }

    /// `ServerConsole.ConsoleColorToHex`.
    pub fn to_hex(self) -> &'static str {
        match self {
            ConsoleColor::Black => "#000000",
            ConsoleColor::Blue => "#0078F8",
            ConsoleColor::Cyan => "#00FFFF",
            ConsoleColor::DarkBlue => "#0058F8",
            ConsoleColor::DarkCyan => "#00B7EB",
            ConsoleColor::DarkGray => "#787878",
            ConsoleColor::DarkGreen => "#005800",
            ConsoleColor::DarkMagenta => "#FF0090",
            ConsoleColor::DarkRed => "#A80020",
            ConsoleColor::DarkYellow => "#AC7C00",
            ConsoleColor::Gray => "#D8D8D8",
            ConsoleColor::Green => "#00B800",
            ConsoleColor::Magenta => "#FF00FF",
            ConsoleColor::Red => "#DC143C",
            ConsoleColor::White => "#FCFCFC",
            ConsoleColor::Yellow => "#F8B800",
        }
    }

    /// `ServerConsole.ColorText`: wraps text in a rich text colour tag.
    pub fn color_text(self, text: &str) -> String {
        format!("<color={}>{text}</color>", self.to_hex())
    }

    /// The ANSI SGR foreground code a terminal shows this colour with.
    pub(crate) fn ansi_code(self) -> u8 {
        match self {
            ConsoleColor::Black => 30,
            ConsoleColor::DarkRed => 31,
            ConsoleColor::DarkGreen => 32,
            ConsoleColor::DarkYellow => 33,
            ConsoleColor::DarkBlue => 34,
            ConsoleColor::DarkMagenta => 35,
            ConsoleColor::DarkCyan => 36,
            ConsoleColor::Gray => 37,
            ConsoleColor::DarkGray => 90,
            ConsoleColor::Red => 91,
            ConsoleColor::Green => 92,
            ConsoleColor::Yellow => 93,
            ConsoleColor::Blue => 94,
            ConsoleColor::Magenta => 95,
            ConsoleColor::Cyan => 96,
            ConsoleColor::White => 97,
        }
    }

    /// `ServerConsole.ConsoleColorToColor`. Several entries are built from 0-255 components with
    /// the float `Color` constructor, so they are far outside 0-1; `Misc.ClosestConsoleColor`
    /// measures distances against these values as they are.
    fn unity_color(self) -> Rgba {
        let rgb = |r: f32, g: f32, b: f32| Rgba([r, g, b, 1.0]);
        match self {
            ConsoleColor::Black => UNITY_BLACK,
            ConsoleColor::Blue => rgb(0.0, 0.0, 1.0),
            ConsoleColor::Cyan => rgb(0.0, 1.0, 1.0),
            ConsoleColor::DarkBlue => rgb(0.0, 88.0, 248.0),
            ConsoleColor::DarkCyan => rgb(0.0, 183.0, 235.0),
            ConsoleColor::DarkGray => UNITY_GRAY,
            ConsoleColor::DarkGreen => rgb(0.0, 88.0, 0.0),
            ConsoleColor::DarkMagenta => rgb(255.0, 0.0, 144.0),
            ConsoleColor::DarkRed => rgb(168.0, 0.0, 32.0),
            ConsoleColor::DarkYellow => rgb(172.0, 124.0, 0.0),
            ConsoleColor::Gray => rgb(216.0, 216.0, 216.0),
            ConsoleColor::Green => UNITY_GREEN,
            ConsoleColor::Magenta => UNITY_MAGENTA,
            ConsoleColor::Red => UNITY_RED,
            ConsoleColor::White => rgb(252.0, 252.0, 252.0),
            ConsoleColor::Yellow => UNITY_YELLOW,
        }
    }
}

/// A `UnityEngine.Color`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rgba([f32; 4]);

impl Rgba {
    /// `Color32` to `Color`: each byte over 255.
    fn from_bytes(r: u8, g: u8, b: u8, a: u8) -> Self {
        Rgba([r, g, b, a].map(|c| f32::from(c) / 255.0))
    }

    /// `Color ==`, which compares as `Vector4`: the squared distance is below `1e-10`.
    fn approx_eq(self, other: Rgba) -> bool {
        // UnityEngine.Vector4.op_Equality: sqrMagnitude < 9.99999944E-11f.
        const EPSILON_SQUARED: f32 = 9.999_999_4e-11;
        let d: f32 = (0..4).map(|i| (self.0[i] - other.0[i]).powi(2)).sum();
        d < EPSILON_SQUARED
    }
}

// UnityEngine.Color static properties.
const UNITY_BLACK: Rgba = Rgba([0.0, 0.0, 0.0, 1.0]);
const UNITY_WHITE: Rgba = Rgba([1.0, 1.0, 1.0, 1.0]);
const UNITY_GRAY: Rgba = Rgba([0.5, 0.5, 0.5, 1.0]);
const UNITY_GREEN: Rgba = Rgba([0.0, 1.0, 0.0, 1.0]);
const UNITY_RED: Rgba = Rgba([1.0, 0.0, 0.0, 1.0]);
const UNITY_MAGENTA: Rgba = Rgba([1.0, 0.0, 1.0, 1.0]);
const UNITY_YELLOW: Rgba = Rgba([1.0, 0.921_568_63, 0.015_686_275, 1.0]);

/// `Misc.TryParseColor` for the `#RRGGBB[AA]` form, which is the only one
/// `PrintFormattedString` passes to it.
fn parse_hex_color(input: &str) -> Option<Rgba> {
    let input = input.strip_prefix('#').unwrap_or(input);
    // `byte.TryParse(..., NumberStyles.HexNumber)` on two-char substrings (whitespace allowed).
    let byte_at = |at: usize| -> Option<u8> {
        let pair = input.get(at..at + 2)?.trim();
        if pair.is_empty() {
            return None;
        }
        u8::from_str_radix(pair, 16).ok()
    };
    if input.chars().count() < 6 {
        return None;
    }
    let (r, g, b) = (byte_at(0)?, byte_at(2)?, byte_at(4)?);
    let a = if input.chars().count() >= 8 {
        byte_at(6)?
    } else {
        u8::MAX
    };
    Some(Rgba::from_bytes(r, g, b, a))
}

/// `Misc.ClosestConsoleColor(color, excludeDark: false)`.
fn closest_console_color(color: Rgba) -> ConsoleColor {
    if color.approx_eq(UNITY_GREEN) {
        return ConsoleColor::Green;
    }
    if color.approx_eq(UNITY_RED) {
        return ConsoleColor::Red;
    }
    if color.approx_eq(UNITY_GRAY) || color.approx_eq(UNITY_WHITE) || color.approx_eq(UNITY_BLACK) {
        return ConsoleColor::White;
    }
    if color.approx_eq(UNITY_MAGENTA) {
        return ConsoleColor::Magenta;
    }
    if color.approx_eq(UNITY_YELLOW) {
        return ConsoleColor::Yellow;
    }
    // Misc._raOrange = Color32(255, 180, 0, 255), Misc._darkGreen = Color32(80, 150, 80, 255).
    if color.approx_eq(Rgba::from_bytes(255, 180, 0, 255)) {
        return ConsoleColor::DarkYellow;
    }
    if color.approx_eq(Rgba::from_bytes(80, 150, 80, 255)) {
        return ConsoleColor::DarkGreen;
    }
    let mut best = ConsoleColor::White;
    let mut best_distance = f64::MAX;
    for candidate in ConsoleColor::ALL {
        let value = candidate.unity_color();
        let distance: f64 = (0..3)
            .map(|i| (f64::from(value.0[i]) - f64::from(color.0[i])).powi(2))
            .sum();
        if distance == 0.0 {
            return candidate;
        }
        if distance < best_distance {
            best_distance = distance;
            best = candidate;
        }
    }
    best
}

/// Finds the first match of `<tag=(.*?)</tag>` (ASCII case-insensitive, `.` not matching a
/// newline) starting at or after `from`. Returns the byte range of the whole match.
fn find_tag(text: &str, open: &str, close: &str, from: usize) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let starts_at = |at: usize, pat: &str| {
        bytes
            .get(at..at + pat.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(pat.as_bytes()))
    };
    let mut start = from;
    while start + open.len() <= bytes.len() {
        if starts_at(start, open) {
            let mut end = start + open.len();
            while end < bytes.len() && bytes[end] != b'\n' {
                if starts_at(end, close) {
                    return Some((start, end + close.len()));
                }
                end += 1;
            }
        }
        start += 1;
    }
    None
}

/// `ServerConsole._sizeRegex.Replace(text, "")`: drops whole `<size=...>...</size>` runs.
fn strip_size_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some((start, end)) = find_tag(text, "<size=", "</size>", at) {
        out.push_str(&text[at..start]);
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

/// `ServerConsole._colorRegex.Split(text)`. The pattern has two capture groups, so each match
/// contributes the whole tag and the part after `<color=` up to `</color>`.
fn split_color_tags(text: &str) -> Vec<&str> {
    const OPEN: &str = "<color=";
    const CLOSE: &str = "</color>";
    let mut pieces = Vec::new();
    let mut at = 0;
    while let Some((start, end)) = find_tag(text, OPEN, CLOSE, at) {
        pieces.push(&text[at..start]);
        pieces.push(&text[start..end]);
        pieces.push(&text[start + OPEN.len()..end - CLOSE.len()]);
        at = end;
    }
    pieces.push(&text[at..]);
    pieces
}

/// `ServerConsole.PrintFormattedString`: splits a log line into the coloured pieces that go to
/// `IServerOutput.AddLog` one by one. `<size>` runs are removed, `<color=X>` runs take colour X
/// (a `ConsoleColor` name or a `#RRGGBB` mapped to the closest console colour). Pieces that are
/// empty or whitespace are kept here; the outputs skip them.
pub fn format_segments(text: &str, default: ConsoleColor) -> Vec<(String, ConsoleColor)> {
    let stripped = strip_size_tags(text);
    let pieces = split_color_tags(stripped.trim());
    let mut out = Vec::with_capacity(pieces.len());
    let mut i = 0;
    while i < pieces.len() {
        let piece = pieces[i];
        let is_tag = piece
            .as_bytes()
            .get(..7)
            .is_some_and(|p| p.eq_ignore_ascii_case(b"<color="));
        if !is_tag {
            out.push((piece.to_owned(), default));
            i += 1;
            continue;
        }
        let after = &piece[7..];
        let Some(name_end) = after.find('>') else {
            // The C# Substring throws here and the rest of the line is lost.
            break;
        };
        let name = after[..name_end].replace(['"', '\''], "");
        let body = &piece[piece.find('>').map_or(piece.len(), |p| p + 1)..];
        let Some(body_end) = body.find('<') else {
            break;
        };
        let body = &body[..body_end];
        let color = if name.starts_with('#') {
            parse_hex_color(&name).map_or(default, closest_console_color)
        } else {
            ConsoleColor::parse(&name).unwrap_or(default)
        };
        out.push((body.to_owned(), color));
        // Skip the inner capture group that follows the whole tag.
        i += 2;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dotnet_values() {
        assert_eq!(ConsoleColor::Gray as u8, 7);
        assert_eq!(ConsoleColor::White as u8, 15);
        for (i, c) in ConsoleColor::ALL.into_iter().enumerate() {
            assert_eq!(c as usize, i);
            assert_eq!(ConsoleColor::parse(c.name()), Some(c));
        }
        assert_eq!(ConsoleColor::parse("darkred"), Some(ConsoleColor::DarkRed));
        assert_eq!(ConsoleColor::parse("12"), Some(ConsoleColor::Red));
        assert_eq!(ConsoleColor::parse("16"), None);
        assert_eq!(
            ConsoleColor::Red.color_text("x"),
            "<color=#DC143C>x</color>"
        );
    }

    #[test]
    fn plain_text_is_one_piece() {
        assert_eq!(
            format_segments("  hello world \n", ConsoleColor::Green),
            vec![("hello world".to_owned(), ConsoleColor::Green)]
        );
    }

    #[test]
    fn color_tags_split_the_line() {
        let segments = format_segments(
            "a <color=red>b</color> c <COLOR=\"#00ff00\">d</color><color=nope>e</color>",
            ConsoleColor::Gray,
        );
        assert_eq!(
            segments,
            vec![
                ("a ".to_owned(), ConsoleColor::Gray),
                ("b".to_owned(), ConsoleColor::Red),
                (" c ".to_owned(), ConsoleColor::Gray),
                ("d".to_owned(), ConsoleColor::Green),
                (String::new(), ConsoleColor::Gray),
                ("e".to_owned(), ConsoleColor::Gray),
                (String::new(), ConsoleColor::Gray),
            ]
        );
    }

    #[test]
    fn size_tags_are_removed_with_their_content() {
        assert_eq!(
            format_segments("x<size=20>big</size>y", ConsoleColor::Gray),
            vec![("xy".to_owned(), ConsoleColor::Gray)]
        );
        // `.` does not match a newline, so this is not a size tag.
        assert_eq!(
            format_segments("<size=2>\n</size>", ConsoleColor::Gray)[0].0,
            "<size=2>\n</size>"
        );
    }

    #[test]
    fn closest_colors() {
        // Exact Unity constants.
        assert_eq!(
            closest_console_color(parse_hex_color("#FF0000").unwrap()),
            ConsoleColor::Red
        );
        assert_eq!(
            closest_console_color(parse_hex_color("#FFFFFF").unwrap()),
            ConsoleColor::White
        );
        assert_eq!(
            closest_console_color(parse_hex_color("#FFB400").unwrap()),
            ConsoleColor::DarkYellow
        );
        // Nearest by distance: the 0-255 entries are far away, so 0-1 entries win.
        assert_eq!(
            closest_console_color(parse_hex_color("#0000F0").unwrap()),
            ConsoleColor::Blue
        );
        assert_eq!(
            closest_console_color(parse_hex_color("#101010").unwrap()),
            ConsoleColor::Black
        );
        assert_eq!(parse_hex_color("#12345"), None);
        assert_eq!(parse_hex_color("#GG0000"), None);
    }
}
