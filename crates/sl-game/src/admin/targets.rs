//! `RAUtils.ProcessPlayerIdOrNamesList`: the players a Remote Admin command targets.
//!
//! The first argument is `id.id.id` (player ids), `name.name` (exact nicknames), or, when the
//! arguments start with `@`, nicknames written `@name.` or `@"name with spaces".`. The host is
//! not a target here: only connected players are searched.

use sl_net::ConnectionId;

use super::Ctx;
use super::text::format_arguments;

/// The targets and the arguments after them (`newargs`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Targets {
    pub players: Vec<ConnectionId>,
    /// `newargs`; `None` when there was a single argument (C# leaves it null).
    pub rest: Option<Vec<String>>,
}

/// The `@...` matches of `@"(.*?)".|@[^\s.]+\.`, left to right, as (start, end) byte ranges.
fn at_matches(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'@' {
            i += 1;
            continue;
        }
        // @"(.*?)". : the shortest quoted run followed by any one character (not a newline).
        if bytes.get(i + 1) == Some(&b'"') {
            let mut found = None;
            let mut j = i + 2;
            while let Some(q) = text[j..].find('"') {
                let close = j + q;
                if close + 1 < bytes.len() {
                    let next = text[close + 1..].chars().next().unwrap_or('\n');
                    if next != '\n' && !text[i + 2..close].contains('\n') {
                        found = Some(close + 1 + next.len_utf8());
                        break;
                    }
                }
                j = close + 1;
            }
            if let Some(end) = found {
                out.push((i, end));
                i = end;
                continue;
            }
        }
        // @[^\s.]+\.
        let run = text[i + 1..]
            .char_indices()
            .find(|(_, c)| c.is_whitespace() || *c == '.')
            .map_or(text.len() - i - 1, |(k, _)| k);
        if run > 0 && bytes.get(i + 1 + run) == Some(&b'.') {
            out.push((i, i + 1 + run + 1));
            i += run + 2;
            continue;
        }
        i += 1;
    }
    out
}

/// `RAUtils.ProcessPlayerIdOrNamesList(args, startindex, out newargs, keepEmptyEntries)`.
pub fn process(ctx: &Ctx, args: &[&str], start: usize, keep_empty: bool) -> Targets {
    let split = |s: &str| -> Vec<String> {
        s.split(' ')
            .filter(|p| keep_empty || !p.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let mut text = format_arguments(args, start);
    let mut players = Vec::new();
    if text.starts_with('@') {
        let original = text.clone();
        for (a, b) in at_matches(&original) {
            let value = &original[a..b];
            if let Some(pos) = text.find(value) {
                text.replace_range(pos..pos + value.len(), "");
            }
            let name = value[1..].replace(['"', '.'], "");
            let found: Vec<ConnectionId> = ctx
                .join_order
                .iter()
                .copied()
                .filter(|c| ctx.player_nickname(*c) == name)
                .collect();
            if let [only] = found[..]
                && !players.contains(&only)
            {
                players.push(only);
            }
        }
        return Targets {
            players,
            rest: Some(split(&text)),
        };
    }
    if let Some(first) = args.get(start).filter(|a| !a.is_empty()) {
        let c = first.chars().next().unwrap_or(' ');
        if c.is_numeric() {
            for part in first.split('.') {
                if let Ok(id) = part.parse::<i32>()
                    && let Some(conn) = ctx.by_player_id(id)
                    && !players.contains(&conn)
                {
                    players.push(conn);
                }
            }
        } else if c.is_alphabetic() {
            for part in first.split('.') {
                for &conn in ctx.join_order {
                    if ctx.player_nickname(conn) == part && !players.contains(&conn) {
                        players.push(conn);
                    }
                }
            }
        }
    }
    let rest = (args.len() > 1).then(|| split(&format_arguments(args, start + 1)));
    Targets { players, rest }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn at_name_matches() {
        let t = "@\"John Doe\". @bob. 5 ";
        let m = at_matches(t);
        assert_eq!(m.len(), 2);
        assert_eq!(&t[m[0].0..m[0].1], "@\"John Doe\".");
        assert_eq!(&t[m[1].0..m[1].1], "@bob.");
        assert!(at_matches("@bob").is_empty());
    }
}
