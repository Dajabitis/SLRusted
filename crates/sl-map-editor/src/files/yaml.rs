//! The YAML subset ProjectMER's map files use: YamlDotNet's block mappings and sequences,
//! plain and quoted scalars, block scalars and flat flow collections. The tree keeps order and
//! quoting, so a map saved here keeps sections this server does not understand.

use std::fmt::Write as _;

#[derive(Clone, Debug, PartialEq)]
pub enum Yaml {
    Scalar { text: String, quoted: bool },
    List(Vec<Yaml>),
    Map(Vec<(String, Yaml)>),
}

impl Default for Yaml {
    fn default() -> Self {
        Self::Map(Vec::new())
    }
}

impl Yaml {
    pub fn plain(text: impl Into<String>) -> Self {
        Self::Scalar {
            text: text.into(),
            quoted: false,
        }
    }

    pub fn string(text: impl Into<String>) -> Self {
        Self::Scalar {
            text: text.into(),
            quoted: true,
        }
    }

    pub fn get(&self, key: &str) -> Option<&Yaml> {
        match self {
            Self::Map(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// The entry's value, inserting an empty mapping when it is missing or not a mapping.
    pub fn section_mut(&mut self, key: &str) -> &mut Vec<(String, Yaml)> {
        if !matches!(self, Self::Map(_)) {
            *self = Self::default();
        }
        let Self::Map(entries) = self else {
            unreachable!("just made a mapping")
        };
        let index = entries
            .iter()
            .position(|(k, _)| k == key)
            .unwrap_or_else(|| {
                entries.push((key.to_owned(), Self::default()));
                entries.len() - 1
            });
        let value = &mut entries[index].1;
        if !matches!(value, Self::Map(_)) {
            *value = Self::default();
        }
        match value {
            Self::Map(entries) => entries,
            _ => unreachable!("just made a mapping"),
        }
    }

    /// Sets an entry of a mapping, keeping its place when it exists.
    pub fn set(&mut self, key: &str, value: Yaml) {
        if let Self::Map(entries) = self {
            match entries.iter_mut().find(|(k, _)| k == key) {
                Some((_, old)) => *old = value,
                None => entries.push((key.to_owned(), value)),
            }
        }
    }

    pub fn remove(&mut self, key: &str) {
        if let Self::Map(entries) = self {
            entries.retain(|(k, _)| k != key);
        }
    }

    pub fn entries(&self) -> &[(String, Yaml)] {
        match self {
            Self::Map(entries) => entries,
            _ => &[],
        }
    }

    pub fn items(&self) -> &[Yaml] {
        match self {
            Self::List(items) => items,
            _ => &[],
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Scalar { text, .. } => Some(text),
            _ => None,
        }
    }

    pub fn parse(source: &str) -> Result<Self, String> {
        let source = source.strip_prefix('\u{feff}').unwrap_or(source);
        let lines: Vec<Line<'_>> = source
            .lines()
            .enumerate()
            .map(|(number, raw)| {
                let body = raw.trim_start_matches(' ');
                Line {
                    number: number + 1,
                    indent: raw.len() - body.len(),
                    text: body.trim_end(),
                    raw,
                }
            })
            .collect();
        let mut parser = Parser {
            lines,
            at: 0,
            depth: 0,
        };
        parser.skip_blank();
        if parser.line().is_some_and(|l| l.text == "---") {
            parser.at += 1;
        }
        let Some(first) = parser.peek() else {
            return Ok(Self::default());
        };
        let value = parser.block(first.indent)?;
        match parser.peek() {
            Some(line) if line.text != "..." => {
                Err(format!("line {}: unexpected text", line.number))
            }
            _ => Ok(value),
        }
    }

    pub fn emit(&self) -> String {
        let mut out = String::new();
        match self {
            Self::Map(entries) if !entries.is_empty() => emit_map(entries, 0, &mut out),
            Self::List(items) if !items.is_empty() => emit_list(items, 0, &mut out),
            other => {
                emit_inline(other, &mut out);
                out.push('\n');
            }
        }
        out
    }
}

fn emit_map(entries: &[(String, Yaml)], indent: usize, out: &mut String) {
    for (key, value) in entries {
        let _ = write!(out, "{:indent$}", "");
        emit_scalar(key, false, out);
        out.push(':');
        emit_value(value, indent, out);
    }
}

fn emit_list(items: &[Yaml], indent: usize, out: &mut String) {
    for item in items {
        let _ = write!(out, "{:indent$}-", "");
        match item {
            Yaml::Map(entries) if !entries.is_empty() => {
                // The first entry shares the dash's line; the rest align with it.
                let mut block = String::new();
                emit_map(entries, indent + 2, &mut block);
                out.push(' ');
                out.push_str(block.trim_start_matches(' '));
            }
            Yaml::List(inner) if !inner.is_empty() => {
                out.push('\n');
                emit_list(inner, indent + 2, out);
            }
            other => {
                out.push(' ');
                emit_inline(other, out);
                out.push('\n');
            }
        }
    }
}

fn emit_value(value: &Yaml, indent: usize, out: &mut String) {
    match value {
        Yaml::Map(entries) if !entries.is_empty() => {
            out.push('\n');
            emit_map(entries, indent + 2, out);
        }
        Yaml::List(items) if !items.is_empty() => {
            out.push('\n');
            emit_list(items, indent, out);
        }
        other => {
            out.push(' ');
            emit_inline(other, out);
            out.push('\n');
        }
    }
}

fn emit_inline(value: &Yaml, out: &mut String) {
    match value {
        Yaml::Scalar { text, quoted } => emit_scalar(text, *quoted, out),
        Yaml::List(_) => out.push_str("[]"),
        Yaml::Map(_) => out.push_str("{}"),
    }
}

fn emit_scalar(text: &str, quoted: bool, out: &mut String) {
    let special_start = text.starts_with([
        ' ', '-', '?', ':', ',', '[', ']', '{', '}', '#', '&', '*', '!', '|', '>', '\'', '"', '%',
        '@', '`',
    ]) && text.parse::<f64>().is_err();
    let plain = !quoted
        && !special_start
        && !text.ends_with([' ', ':'])
        && !text.contains(": ")
        && !text.contains(" #")
        && !text.chars().any(char::is_control);
    if plain {
        out.push_str(text);
        return;
    }
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[derive(Clone, Copy)]
struct Line<'a> {
    number: usize,
    indent: usize,
    text: &'a str,
    raw: &'a str,
}

struct Parser<'a> {
    lines: Vec<Line<'a>>,
    at: usize,
    depth: usize,
}

/// Nesting beyond anything a map file has; keeps a hostile file from exhausting the stack.
const MAX_DEPTH: usize = 32;

impl<'a> Parser<'a> {
    fn line(&self) -> Option<Line<'a>> {
        self.lines.get(self.at).copied()
    }

    fn skip_blank(&mut self) {
        while self
            .line()
            .is_some_and(|l| l.text.is_empty() || l.text.starts_with('#'))
        {
            self.at += 1;
        }
    }

    fn peek(&mut self) -> Option<Line<'a>> {
        self.skip_blank();
        self.line()
    }

    fn block(&mut self, indent: usize) -> Result<Yaml, String> {
        self.depth += 1;
        let line = self.peek().ok_or("unexpected end of file")?;
        if self.depth > MAX_DEPTH {
            return Err(format!("line {}: nested too deeply", line.number));
        }
        let value = if is_item(line.text) {
            self.list(indent)
        } else if split_key(line.text).is_some() {
            self.map(indent)
        } else {
            self.at += 1;
            self.scalar(line.text, line.number, indent)
        };
        self.depth -= 1;
        value
    }

    fn map(&mut self, indent: usize) -> Result<Yaml, String> {
        let mut entries = Vec::new();
        while let Some(line) = self.peek() {
            if line.indent < indent || line.text == "..." {
                break;
            }
            if line.indent > indent || is_item(line.text) {
                return Err(format!("line {}: bad indentation", line.number));
            }
            let (key, rest) = split_key(line.text)
                .ok_or_else(|| format!("line {}: expected `key: value`", line.number))?;
            self.at += 1;
            let value = self.value(rest, line.number, indent, true)?;
            entries.push((key, value));
        }
        Ok(Yaml::Map(entries))
    }

    fn list(&mut self, indent: usize) -> Result<Yaml, String> {
        let mut items = Vec::new();
        while let Some(line) = self.peek() {
            if line.indent < indent || !is_item(line.text) {
                break;
            }
            if line.indent > indent {
                return Err(format!("line {}: bad indentation", line.number));
            }
            let rest = line.text[1..].trim_start_matches(' ');
            if !rest.is_empty() && (is_item(rest) || split_key(rest).is_some()) {
                // `- key: value`: the item is a block starting where the key does.
                let inner = indent + (line.text.len() - rest.len());
                self.lines[self.at] = Line {
                    indent: inner,
                    text: rest,
                    ..line
                };
                items.push(self.block(inner)?);
            } else {
                self.at += 1;
                items.push(self.value(rest, line.number, indent, false)?);
            }
        }
        Ok(Yaml::List(items))
    }

    /// What follows `key:` or `-`: something on the same line, or a deeper block. A mapping's
    /// sequence may sit at the mapping's own indentation.
    fn value(
        &mut self,
        rest: &str,
        number: usize,
        indent: usize,
        in_map: bool,
    ) -> Result<Yaml, String> {
        if !rest.is_empty() && !rest.starts_with('#') {
            return self.scalar(rest, number, indent);
        }
        match self.peek() {
            Some(next) if next.indent > indent => self.block(next.indent),
            Some(next) if in_map && next.indent == indent && is_item(next.text) => {
                self.block(indent)
            }
            _ => Ok(Yaml::plain("")),
        }
    }

    fn scalar(&mut self, text: &str, number: usize, indent: usize) -> Result<Yaml, String> {
        let at_line = |e: &str| format!("line {number}: {e}");
        if let Some(style @ ('|' | '>')) = text.chars().next() {
            return Ok(self.block_scalar(style, &text[1..], indent));
        }
        if text.starts_with(['"', '\'']) {
            let mut whole = text.to_owned();
            loop {
                match unquote(&whole) {
                    Ok((value, rest)) => {
                        let rest = rest.trim_start();
                        if !rest.is_empty() && !rest.starts_with('#') {
                            return Err(at_line("text after a quoted value"));
                        }
                        return Ok(Yaml::string(value));
                    }
                    Err(Unquote::Open) => {
                        // Folded over the next line.
                        let next = self
                            .line()
                            .ok_or_else(|| at_line("unterminated quoted value"))?;
                        self.at += 1;
                        whole.push(' ');
                        whole.push_str(next.text);
                    }
                    Err(Unquote::Bad) => return Err(at_line("bad escape in a quoted value")),
                }
            }
        }
        if text.starts_with(['[', '{']) {
            let mut flow = Flow {
                rest: text,
                depth: 0,
            };
            let value = flow.value().map_err(at_line)?;
            let rest = flow.rest.trim_start();
            if !rest.is_empty() && !rest.starts_with('#') {
                return Err(at_line("text after a flow collection"));
            }
            return Ok(value);
        }
        let text = text.split(" #").next().unwrap_or(text).trim_end();
        Ok(Yaml::plain(text))
    }

    fn block_scalar(&mut self, style: char, header: &str, indent: usize) -> Yaml {
        let keep = header.contains('+');
        let strip = header.contains('-');
        let mut lines: Vec<&str> = Vec::new();
        let mut inner = None;
        while let Some(line) = self.line() {
            if line.text.is_empty() {
                lines.push("");
            } else if line.indent > indent {
                let inner = *inner.get_or_insert(line.indent);
                lines.push(&line.raw[inner.min(line.indent)..]);
            } else {
                break;
            }
            self.at += 1;
        }
        let trailing = lines.iter().rev().take_while(|l| l.is_empty()).count();
        lines.truncate(lines.len() - trailing);
        let mut text = String::new();
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                // Folding joins lines with a space; each blank line between them is a break.
                match (style, line.is_empty(), lines[i - 1].is_empty()) {
                    ('>', false, false) => text.push(' '),
                    ('>', false, true) => {}
                    _ => text.push('\n'),
                }
            }
            text.push_str(line);
        }
        if keep {
            text.push_str(&"\n".repeat(trailing + 1));
        } else if !strip && !text.is_empty() {
            text.push('\n');
        }
        Yaml::string(text)
    }
}

fn is_item(text: &str) -> bool {
    text == "-" || text.starts_with("- ")
}

/// `key: rest`, with a plain or quoted key.
fn split_key(text: &str) -> Option<(String, &str)> {
    if text.starts_with(['"', '\'']) {
        let (key, rest) = unquote(text).ok()?;
        let rest = rest.trim_start().strip_prefix(':')?;
        return (rest.is_empty() || rest.starts_with(' ')).then(|| (key, rest.trim_start()));
    }
    if text.starts_with(['[', '{', '|', '>']) {
        return None;
    }
    let at = text
        .match_indices(':')
        .map(|(i, _)| i)
        .find(|&i| matches!(text.as_bytes().get(i + 1), None | Some(b' ')))?;
    Some((
        text[..at].trim_end().to_owned(),
        text[at + 1..].trim_start(),
    ))
}

enum Unquote {
    /// The closing quote is not on this line.
    Open,
    Bad,
}

/// The value of a leading quoted scalar, and the text after its closing quote.
fn unquote(text: &str) -> Result<(String, &str), Unquote> {
    let mut chars = text.char_indices();
    let (_, quote) = chars.next().ok_or(Unquote::Open)?;
    let mut value = String::new();
    while let Some((i, c)) = chars.next() {
        if c == quote {
            let rest = &text[i + 1..];
            if quote == '\'' && rest.starts_with('\'') {
                chars.next();
                value.push('\'');
                continue;
            }
            return Ok((value, rest));
        }
        if c != '\\' || quote == '\'' {
            value.push(c);
            continue;
        }
        let (_, escape) = chars.next().ok_or(Unquote::Open)?;
        let digits = match escape {
            'n' => {
                value.push('\n');
                continue;
            }
            'r' => {
                value.push('\r');
                continue;
            }
            't' => {
                value.push('\t');
                continue;
            }
            '0' => {
                value.push('\0');
                continue;
            }
            '"' | '\\' | '/' | ' ' => {
                value.push(escape);
                continue;
            }
            'x' => 2,
            'u' => 4,
            'U' => 8,
            _ => return Err(Unquote::Bad),
        };
        let mut code = 0u32;
        for _ in 0..digits {
            let (_, d) = chars.next().ok_or(Unquote::Bad)?;
            code = (code << 4) | d.to_digit(16).ok_or(Unquote::Bad)?;
        }
        value.push(char::from_u32(code).ok_or(Unquote::Bad)?);
    }
    Err(Unquote::Open)
}

/// `[a, b]` and `{a: b}` on one line.
struct Flow<'a> {
    rest: &'a str,
    depth: usize,
}

impl Flow<'_> {
    fn eat(&mut self, c: char) -> bool {
        self.rest = self.rest.trim_start();
        match self.rest.strip_prefix(c) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    fn atom(&mut self, stops: &[char]) -> Result<Yaml, &'static str> {
        self.rest = self.rest.trim_start();
        if self.rest.starts_with(['"', '\'']) {
            let (value, rest) = unquote(self.rest).map_err(|_| "unterminated quoted value")?;
            self.rest = rest;
            return Ok(Yaml::string(value));
        }
        let end = self
            .rest
            .find(stops)
            .ok_or("unterminated flow collection")?;
        let text = self.rest[..end].trim_end().to_owned();
        self.rest = &self.rest[end..];
        Ok(Yaml::plain(text))
    }

    fn value(&mut self) -> Result<Yaml, &'static str> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("nested too deeply");
        }
        let value = if self.eat('[') {
            let mut items = Vec::new();
            while !self.eat(']') {
                items.push(self.value()?);
                if !self.eat(',') && !self.rest.trim_start().starts_with(']') {
                    return Err("expected `,` or `]`");
                }
            }
            Yaml::List(items)
        } else if self.eat('{') {
            let mut entries = Vec::new();
            while !self.eat('}') {
                let Yaml::Scalar { text: key, .. } = self.atom(&[':', ',', '}'])? else {
                    return Err("bad key");
                };
                if !self.eat(':') {
                    return Err("expected `:`");
                }
                entries.push((key, self.value()?));
                if !self.eat(',') && !self.rest.trim_start().starts_with('}') {
                    return Err("expected `,` or `}`");
                }
            }
            Yaml::Map(entries)
        } else {
            self.atom(&[',', ']', '}'])?
        };
        self.depth -= 1;
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: &str = "\
primitives:
  a1b2:
    primitive_type: Cube
    color: '#FF0000'
    position: (1.000, 2.000, -3.000)
    room: Surface_Undefined_Outside
    index: -1
lights: {}
player_spawnpoints:
  s:
    roles:
    - ClassD
    - Scientist
lockers:
  x:
    loot:
    - target_item: Medkit
      chance: 50
    - target_item: Radio
      chance: 10
texts:
  t:
    text: \"line\\n<b>two</b>: \\\"q\\\"\"
    folded: >-
      one
      two

      three
";

    #[test]
    fn reads_what_yaml_dot_net_writes() {
        let map = Yaml::parse(MAP).unwrap();
        let a = map.get("primitives").unwrap().get("a1b2").unwrap();
        assert_eq!(a.get("color").unwrap().text(), Some("#FF0000"));
        assert_eq!(
            a.get("position").unwrap().text(),
            Some("(1.000, 2.000, -3.000)")
        );
        assert_eq!(a.get("index").unwrap().text(), Some("-1"));
        assert_eq!(map.get("lights"), Some(&Yaml::Map(vec![])));
        let roles = map
            .get("player_spawnpoints")
            .and_then(|s| s.get("s")?.get("roles"))
            .unwrap();
        assert_eq!(roles.items().len(), 2);
        let loot = map
            .get("lockers")
            .and_then(|s| s.get("x")?.get("loot"))
            .unwrap();
        assert_eq!(loot.items()[1].get("chance").unwrap().text(), Some("10"));
        let text = map.get("texts").unwrap().get("t").unwrap();
        assert_eq!(
            text.get("text").unwrap().text(),
            Some("line\n<b>two</b>: \"q\"")
        );
        assert_eq!(text.get("folded").unwrap().text(), Some("one two\nthree"));
    }

    #[test]
    fn a_saved_map_reads_back_unchanged() {
        let map = Yaml::parse(MAP).unwrap();
        assert_eq!(Yaml::parse(&map.emit()).unwrap(), map);
    }

    #[test]
    fn flow_collections_and_comments() {
        let y = Yaml::parse("# c\na: [1, 'two', {b: 3}] # end\nb: 5 # five\nc:\n").unwrap();
        assert_eq!(y.get("a").unwrap().items().len(), 3);
        assert_eq!(y.get("b").unwrap().text(), Some("5"));
        assert_eq!(y.get("c").unwrap().text(), Some(""));
    }

    #[test]
    fn malformed_files_are_errors_with_a_line() {
        for bad in [
            "a: \"open",
            "a: 1\n   b: 2\n",
            "a: [1, 2",
            "just text\nmore: 1\n",
            "a: \"\\q\"",
        ] {
            assert!(Yaml::parse(bad).unwrap_err().contains("line "), "{bad}");
        }
        assert!(Yaml::parse(&"[".repeat(5000)).is_err());
        let deep: String = (0..100).map(|i| format!("{:i$}a:\n", "")).collect();
        assert!(Yaml::parse(&deep).is_err());
        assert_eq!(Yaml::parse("").unwrap(), Yaml::default());
    }
}
