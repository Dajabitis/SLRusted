//! Text helpers of the Remote Admin: `RemoteAdminResponse` serialization, query splitting and
//! the rich text helpers of `Misc`.

/// `RemoteAdminResponse.RemoteAdminResponseFlags.Successful`.
const RESPONSE_SUCCESSFUL: u8 = 1;
/// `RemoteAdminResponse.RemoteAdminResponseFlags.LogInConsole`.
const RESPONSE_LOG_IN_CONSOLE: u8 = 2;
/// `RemoteAdminResponse.HeaderSize`: flags, then the content's byte length (big endian).
const RESPONSE_HEADER_SIZE: usize = 5;

/// `RemoteAdminResponse.Serialize`: flags, the UTF-8 length of the content as a big endian
/// int, the content, then the override display. Empty strings count as null.
pub fn serialize_response(
    content: &str,
    success: bool,
    log_in_console: bool,
    override_display: &str,
) -> Vec<u8> {
    let mut flags = 0;
    if success {
        flags |= RESPONSE_SUCCESSFUL;
    }
    if log_in_console {
        flags |= RESPONSE_LOG_IN_CONSOLE;
    }
    let mut out = Vec::with_capacity(RESPONSE_HEADER_SIZE + content.len() + override_display.len());
    out.push(flags);
    out.extend_from_slice(&(content.len() as i32).to_be_bytes());
    out.extend_from_slice(content.as_bytes());
    out.extend_from_slice(override_display.as_bytes());
    out
}

/// `QueryProcessor.SpaceArray` split: `Split(' ', 512, RemoveEmptyEntries)`. The last of the
/// 512 pieces keeps the rest of the line (with its spaces, without leading ones).
pub fn split_query(query: &str) -> Vec<String> {
    const MAX_PIECES: usize = 512;
    let mut out = Vec::new();
    let mut rest = query;
    loop {
        rest = rest.trim_start_matches(' ');
        if rest.is_empty() {
            break;
        }
        if out.len() == MAX_PIECES - 1 {
            out.push(rest.to_owned());
            break;
        }
        match rest.find(' ') {
            Some(i) => {
                out.push(rest[..i].to_owned());
                rest = &rest[i..];
            }
            None => {
                out.push(rest.to_owned());
                break;
            }
        }
    }
    out
}

/// The tags `Misc.TagRegex` recognizes, in its alternation order.
const RICH_TEXT_TAGS: &[&str] = &[
    "align",
    "allcaps",
    "alpha",
    "b",
    "color",
    "cspace",
    "font",
    "font-weight",
    "gradient",
    "i",
    "indent",
    "line-height",
    "line-indent",
    "link",
    "lowercase",
    "margin",
    "mark",
    "mspace",
    "nobr",
    "noparse",
    "page",
    "pos",
    "rotate",
    "s",
    "size",
    "smallcaps",
    "space",
    "sprite",
    "style",
    "sub",
    "sup",
    "u",
    "uppercase",
    "voffset",
    "width",
];

/// The matches of `Misc.TagRegex` (`<(\/?(tags))[^<>]*>`): group 1 of each, left to right.
fn rich_text_tags(content: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(off) = content[i..].find('<') {
        let start = i + off + 1;
        let after = &content[start..];
        let (slash, name_start) = match after.strip_prefix('/') {
            Some(rest) => (true, rest),
            None => (false, after),
        };
        // The first alternative that is a prefix wins; what follows it only has to reach a
        // '>' before any '<'.
        let closing = name_start.find(['<', '>']);
        let matched = closing
            .filter(|&c| name_start.as_bytes()[c] == b'>')
            .and_then(|c| {
                RICH_TEXT_TAGS
                    .iter()
                    .find(|t| name_start[..c].starts_with(*t))
                    .map(|t| (t, c))
            });
        match matched {
            Some((tag, c)) => {
                out.push(if slash {
                    format!("/{tag}")
                } else {
                    (*tag).to_owned()
                });
                i = start + usize::from(slash) + c + 1;
            }
            None => i = start,
        }
    }
    out
}

/// `Misc.CloseAllRichTextTags`: appends a closing tag for every opening one left open, by tag
/// in order of first appearance.
pub fn close_all_rich_text_tags(content: &str) -> String {
    if content.is_empty() {
        return String::new();
    }
    let mut counts: Vec<(String, i32)> = Vec::new();
    for tag in rich_text_tags(content) {
        let key = tag.to_lowercase();
        match counts.iter_mut().find(|(k, _)| *k == key) {
            Some((_, n)) => *n += 1,
            None => counts.push((key, 1)),
        }
    }
    let mut out = content.to_owned();
    for (key, n) in counts.iter().filter(|(k, _)| !k.starts_with('/')) {
        let closed = counts
            .iter()
            .find(|(k, _)| k.strip_prefix('/') == Some(key.as_str()))
            .map_or(0, |(_, c)| *c);
        for _ in 0..(n - closed) {
            out.push_str("</");
            out.push_str(key);
            out.push('>');
        }
    }
    out
}

/// `Misc.SanitizeRichText`.
pub fn sanitize_rich_text(content: &str, open: &str, close: &str) -> String {
    content
        .replace('<', open)
        .replace("\\u003c", open)
        .replace('>', close)
        .replace("\\u003e", close)
}

/// `PlayerPermissions.ToString()`: a `[Flags]` enum prints the names of its set flags joined
/// by ", ", or the number when some bits have no name.
pub fn permission_flags_name(value: u64) -> String {
    let names = sl_admin::permissions::PERMISSION_NAMES;
    if let Some((_, name)) = names.iter().find(|(v, _)| *v == value) {
        return (*name).to_owned();
    }
    let mut rest = value;
    let mut parts = Vec::new();
    for (v, name) in names.iter().rev() {
        if *v != 0 && rest & v == *v {
            parts.push(*name);
            rest &= !v;
        }
    }
    if value == 0 || rest != 0 {
        return value.to_string();
    }
    parts.reverse();
    parts.join(", ")
}

/// `RAUtils.FormatArguments`: the arguments from `index` on, each followed by a space.
pub fn format_arguments(args: &[&str], index: usize) -> String {
    let mut out = String::new();
    for a in args.iter().skip(index) {
        out.push_str(a);
        out.push(' ');
    }
    out
}

/// `bool.TryParse`: "true" or "false", ignoring case and surrounding whitespace; "1" and "0"
/// are not accepted.
pub fn parse_bool(text: &str) -> Option<bool> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("true") {
        Some(true)
    } else if text.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

/// `float.TryParse` for a finite value.
pub fn parse_float(text: &str) -> Option<f32> {
    parse_float_any(text).filter(|v| v.is_finite())
}

/// `float.TryParse` as the console commands use it: surrounding whitespace is ignored,
/// `NaN`/`Infinity` are valid values, and the invariant culture's group separators are accepted.
pub fn parse_float_any(text: &str) -> Option<f32> {
    let text = text.trim();
    if text.contains(',') {
        let grouped: String = text.chars().filter(|c| *c != ',').collect();
        return grouped.parse::<f32>().ok();
    }
    text.parse::<f32>().ok()
}

/// .NET's `float.ToString()` for the values the Remote Admin prints: the shortest text that
/// round-trips, without an exponent for ordinary magnitudes.
pub fn format_float(v: f32) -> String {
    if v.is_nan() {
        return "NaN".to_owned();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    let s = format!("{v}");
    if s == "-0" { "-0".to_owned() } else { s }
}

/// .NET's fixed-point format (`float.ToString("F2")`): `decimals` digits after the point.
pub fn format_float_fixed(v: f32, decimals: usize) -> String {
    if v.is_nan() {
        return "NaN".to_owned();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    format!("{v:.decimals$}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_layout() {
        let r = serialize_response("PING#ok", true, true, "");
        assert_eq!(r[0], RESPONSE_SUCCESSFUL | RESPONSE_LOG_IN_CONSOLE);
        assert_eq!(&r[1..5], &7i32.to_be_bytes());
        assert_eq!(&r[5..], b"PING#ok");
        let r = serialize_response("é", false, false, "X");
        assert_eq!(r[0], 0);
        assert_eq!(&r[1..5], &2i32.to_be_bytes());
        assert_eq!(&r[5..], "éX".as_bytes());
    }

    #[test]
    fn float_tryparse_keeps_non_finite_values() {
        assert!(parse_float_any("NaN").is_some_and(f32::is_nan));
        assert_eq!(parse_float_any("Infinity"), Some(f32::INFINITY));
        assert_eq!(parse_float_any("1,000"), Some(1000.0));
        assert_eq!(parse_float("NaN"), None);
        assert_eq!(parse_float_any("word"), None);
    }

    #[test]
    fn fixed_float_keeps_two_decimals() {
        assert_eq!(format_float_fixed(240.0, 2), "240.00");
        assert_eq!(format_float_fixed(59.999, 2), "60.00");
        assert_eq!(format_float_fixed(-0.001, 2), "-0.00");
        assert_eq!(format_float_fixed(f32::INFINITY, 2), "Infinity");
        assert_eq!(format_float_fixed(f32::NAN, 2), "NaN");
    }

    #[test]
    fn query_split() {
        assert_eq!(split_query("  fc  2  ClassD "), vec!["fc", "2", "ClassD"]);
        let long: String = (0..600).map(|i| format!("{i} ")).collect();
        let parts = split_query(long.trim());
        assert_eq!(parts.len(), 512);
        assert!(parts[511].starts_with("511 512 "));
    }

    #[test]
    fn closes_open_tags() {
        assert_eq!(
            close_all_rich_text_tags("<color=red>a<b>b</b>"),
            "<color=red>a<b>b</b></color>"
        );
        // <size=..> matches the "s" alternative first, so it closes as </s>.
        assert_eq!(close_all_rich_text_tags("<size=5>x"), "<size=5>x</s>");
        assert_eq!(close_all_rich_text_tags("a < b"), "a < b");
        assert_eq!(close_all_rich_text_tags(""), "");
    }

    #[test]
    fn sanitizes() {
        assert_eq!(sanitize_rich_text("<b>x</b>", "[", "]"), "[b]x[/b]");
    }

    #[test]
    fn permission_names() {
        use sl_admin::permissions::perm;
        assert_eq!(
            permission_flags_name(perm::KICKING_AND_SHORT_TERM_BANNING),
            "KickingAndShortTermBanning"
        );
        assert_eq!(
            permission_flags_name(perm::KICKING_AND_SHORT_TERM_BANNING | perm::BANNING_UP_TO_DAY),
            "KickingAndShortTermBanning, BanningUpToDay"
        );
    }
}
