//! `perm`: ranks and permissions of players, kept in SQLite and changed by commands. The Remote
//! Admin and plugins ask the same [`Book`], so both always get the same answer.

mod change;
mod line;
mod store;

use std::collections::{BTreeMap, HashSet};

pub use change::{Actor, Change, Failure, Target};
pub use line::is_line;
pub use store::{LogLine, LogOf, News, PermStore, StoreError};

/// The rank of every player who has no other one. It has no weight and cannot be removed.
pub const DEFAULT_RANK: &str = "default";
/// Permissions of the Remote Admin are `ra.<name>`, and only `ra.` entries give them.
pub const RA_PREFIX: &str = "ra.";
/// Every permission of the Remote Admin.
pub const RA_ALL: &str = "ra.*";
/// The map editor's permissions, each `ra.map-editor.<command>`; written alone it is all of them.
pub const MAP_EDITOR: &str = "ra.map-editor";
/// The `rspark` command.
pub const RSPARK: &str = "ra.rspark";
/// The commands below `mapeditor`.
pub const MAP_EDITOR_COMMANDS: [&str; 22] = [
    "list",
    "load",
    "unload",
    "create",
    "delete",
    "save",
    "merge",
    "objimport",
    "diff",
    "toolgun",
    "select",
    "position",
    "rotation",
    "scale",
    "modify",
    "undo",
    "redo",
    "copy",
    "paste",
    "snap",
    "align",
    "indicators",
];
/// Every permission of plugins.
pub const EVERYTHING: &str = ".*";
const ONE_LEVEL: &str = ".*";
const ALL_LEVELS: &str = ".^*";
const MAX_PERMISSION: usize = 128;
const MAX_NAME: usize = 32;

/// Permissions given (`true`) or refused (`false`).
pub type Entries = BTreeMap<String, bool>;

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rank {
    pub name: String,
    /// The badge in the game; empty shows none.
    pub title: String,
    pub color: String,
    /// Decides which rank is shown, which one wins, and who may change or kick whom.
    pub weight: u8,
    /// The badge is hidden until the player shows it.
    pub hidden: bool,
    pub entries: Entries,
    /// Ranks whose permissions this one has too.
    pub parents: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct User {
    /// The nickname when the user was last changed, only to be shown.
    pub nickname: String,
    pub entries: Entries,
    pub ranks: Vec<String>,
}

/// Every rank and every player who has something of their own.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Book {
    pub ranks: BTreeMap<String, Rank>,
    pub users: BTreeMap<String, User>,
}

impl Default for Book {
    fn default() -> Self {
        let rank = Rank {
            name: DEFAULT_RANK.to_owned(),
            ..Rank::default()
        };
        Self {
            ranks: BTreeMap::from([(DEFAULT_RANK.to_owned(), rank)]),
            users: BTreeMap::new(),
        }
    }
}

/// Why a permission is given or refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub given: bool,
    /// The entry that decided.
    pub entry: String,
    /// The rank the entry is in; `None` for the player's own.
    pub rank: Option<String>,
}

/// Entries that count together, each with the rank it is in.
type Layer<'a> = Vec<(Option<&'a str>, &'a Entries)>;

/// What somebody has. The first layer with an answer decides: the player's own entries, then those
/// of each rank by weight, each followed by what it inherits.
#[derive(Debug, Default)]
pub struct Holder<'a> {
    layers: Vec<Layer<'a>>,
}

/// An answer with its reason, such as "yes, shop.* = true (rank vip)".
pub fn describe(verdict: Option<&Verdict>) -> String {
    store::describe(verdict)
}

impl Holder<'_> {
    /// `permission` as [`permission_name`] writes it.
    pub fn verdict(&self, permission: &str) -> Option<Verdict> {
        self.layers
            .iter()
            .find_map(|layer| decide(layer, permission))
    }

    pub fn has(&self, permission: &str) -> bool {
        self.verdict(permission).is_some_and(|v| v.given)
    }

    /// Whether any command of the map editor may be used.
    pub fn has_map_editor(&self) -> bool {
        MAP_EDITOR_COMMANDS
            .iter()
            .any(|command| self.has(&map_editor_permission(command)))
    }

    /// Whether everything a pattern stands for is held, with nothing below it refused.
    pub fn has_all(&self, pattern: &str) -> bool {
        self.has(pattern)
            && (!pattern.ends_with('*')
                || !self
                    .entries()
                    .any(|(entry, given)| !given && covers(pattern, entry).is_some()))
    }

    fn entries(&self) -> impl Iterator<Item = (&str, bool)> {
        self.layers
            .iter()
            .flatten()
            .flat_map(|(_, entries)| entries.iter().map(|(e, given)| (e.as_str(), *given)))
    }

    /// Everything given, as written. Something below a pattern may still be refused.
    pub fn given(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        self.entries()
            .filter(|(entry, given)| *given && seen.insert(*entry) && self.has(entry))
            .map(|(entry, _)| entry.to_owned())
            .collect()
    }
}

/// The most exact entry of a layer decides, and a refusal over its equal.
fn decide(layer: &Layer, permission: &str) -> Option<Verdict> {
    let mut best: Option<(Exactness, Verdict)> = None;
    for (rank, entries) in layer {
        for (entry, given) in *entries {
            let Some(exactness) = covers(entry, permission) else {
                continue;
            };
            if best.as_ref().is_none_or(|(before, verdict)| {
                exactness > *before || (exactness == *before && verdict.given && !given)
            }) {
                let verdict = Verdict {
                    given: *given,
                    entry: entry.clone(),
                    rank: rank.map(str::to_owned),
                };
                best = Some((exactness, verdict));
            }
        }
    }
    best.map(|(_, verdict)| verdict)
}

pub fn map_editor_permission(command: &str) -> String {
    format!("{MAP_EDITOR}.{command}")
}

/// Bytes named in front of the stars, then how few levels they reach.
type Exactness = (usize, std::cmp::Reverse<usize>);

/// Splits `a.b.*.*` into `a.b` and the levels its stars reach, 0 without stars.
fn split_stars(entry: &str) -> (&str, usize) {
    if let Some(named) = entry.strip_suffix(ALL_LEVELS) {
        return (named, usize::MAX);
    }
    let (mut named, mut levels) = (entry, 0);
    while let Some(rest) = named.strip_suffix(ONE_LEVEL) {
        (named, levels) = (rest, levels + 1);
    }
    (named, levels)
}

/// How exactly an entry names the permission, `None` when it does not cover it.
fn covers(entry: &str, permission: &str) -> Option<Exactness> {
    if entry == permission {
        return Some((usize::MAX, std::cmp::Reverse(0)));
    }
    if entry == RA_ALL {
        return permission
            .starts_with(RA_PREFIX)
            .then_some((RA_PREFIX.len(), std::cmp::Reverse(usize::MAX)));
    }
    let (named, levels) = split_stars(entry);
    if levels == 0 {
        return None;
    }
    if named.is_empty() {
        // The Remote Admin is never given by accident.
        return (!permission.starts_with(RA_PREFIX)).then_some((0, std::cmp::Reverse(levels)));
    }
    let below = permission.strip_prefix(named)?;
    if !below.starts_with('.') || below.len() < 2 {
        return None;
    }
    let reached = levels == usize::MAX
        || (!below.ends_with(ALL_LEVELS) && below.matches('.').count() <= levels);
    reached.then_some((named.len(), std::cmp::Reverse(levels)))
}

/// A permission as it is kept and compared: in small letters, with one spelling for "all".
pub fn permission_name(text: &str) -> Result<String, String> {
    let text = text.trim().to_lowercase();
    let (named, levels) = split_stars(&text);
    if text == "*" || (named.is_empty() && levels > 0) {
        return Ok(EVERYTHING.to_owned());
    }
    if format!("{named}.") == RA_PREFIX && levels > 0 {
        return Ok(RA_ALL.to_owned());
    }
    if named == MAP_EDITOR {
        return Ok(format!("{MAP_EDITOR}{ONE_LEVEL}"));
    }
    let wrong = named.is_empty()
        || text.len() > MAX_PERMISSION
        || named.starts_with('-')
        || named.split('.').any(str::is_empty)
        || named
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "*^<>\"'".contains(c));
    if wrong {
        return Err(format!(
            "\"{text}\" is not a permission. Examples: myplugin.heal, myplugin.*, myplugin.^*, {RA_ALL}"
        ));
    }
    Ok(text)
}

/// The name of a rank as it is kept: small letters, digits, `_` and `-`.
pub fn rank_name(text: &str) -> Result<String, String> {
    let name = text.trim().to_lowercase();
    let fits = (1..=MAX_NAME).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if fits {
        Ok(name)
    } else {
        Err(format!(
            "\"{text}\" cannot be the name of a rank. Use up to {MAX_NAME} letters, digits, _ and -."
        ))
    }
}

/// A user id with its ending. Nicknames are refused, anybody can take one.
pub fn user_id(text: &str) -> Result<String, String> {
    let id = text.trim().to_lowercase();
    let fits = id.split_once('@').is_some_and(|(number, kind)| {
        let digits = number.bytes().all(|b| b.is_ascii_digit());
        digits
            && match kind {
                "steam" => number.len() == 17,
                "discord" => (17..=20).contains(&number.len()),
                _ => false,
            }
    });
    if fits {
        Ok(id)
    } else {
        Err(format!(
            "\"{text}\" is not a user ID. Write it with its ending, such as 76561198000000000@steam \
             or 123456789012345678@discord, or use the number of a player on the server."
        ))
    }
}

impl Book {
    pub fn rank(&self, name: &str) -> Option<&Rank> {
        self.ranks.get(&name.to_lowercase())
    }

    /// The ranks of a player, the one with the most weight first. Never empty.
    pub fn ranks_of(&self, id: &str) -> Vec<&Rank> {
        let mut ranks: Vec<&Rank> = self
            .users
            .get(id)
            .into_iter()
            .flat_map(|user| &user.ranks)
            .filter_map(|name| self.ranks.get(name))
            .collect();
        ranks.sort_by_key(|rank| std::cmp::Reverse(rank.weight));
        if ranks.is_empty() {
            ranks.extend(self.ranks.get(DEFAULT_RANK));
        }
        ranks
    }

    pub fn weight_of(&self, id: &str) -> u8 {
        self.ranks_of(id).first().map_or(0, |rank| rank.weight)
    }

    /// What a player has. `instead` is a rank set only until they leave, which then counts in
    /// place of theirs.
    pub fn player(&self, id: &str, instead: Option<&str>) -> Holder<'_> {
        let ranks = match instead {
            Some(name) => self.rank(name).into_iter().collect(),
            None => self.ranks_of(id),
        };
        let own = self.users.get(id);
        let mut layers: Vec<Layer> = own
            .map(|user| vec![(None, &user.entries)])
            .into_iter()
            .collect();
        // Ranks of the same weight count as one, so that a refusal wins between them.
        for same in ranks.chunk_by(|a, b| a.weight == b.weight) {
            layers.extend(self.layers(same));
        }
        Holder { layers }
    }

    /// What a rank gives by itself.
    pub fn rank_holder(&self, name: &str) -> Holder<'_> {
        let ranks: Vec<&Rank> = self.rank(name).into_iter().collect();
        Holder {
            layers: self.layers(&ranks),
        }
    }

    /// The entries of the ranks, then those they inherit, then what these inherit.
    fn layers<'a>(&'a self, ranks: &[&'a Rank]) -> Vec<Layer<'a>> {
        let mut layers = Vec::new();
        // Ranks may inherit from each other in a circle.
        let mut seen: HashSet<&str> = HashSet::new();
        let mut next: Vec<&Rank> = ranks.to_vec();
        while !next.is_empty() {
            next.retain(|rank| seen.insert(&rank.name));
            layers.push(
                next.iter()
                    .map(|rank| (Some(rank.name.as_str()), &rank.entries))
                    .collect(),
            );
            next = next
                .iter()
                .flat_map(|rank| &rank.parents)
                .filter_map(|name| self.ranks.get(name))
                .collect();
        }
        layers
    }

    pub fn members<'a>(&'a self, rank: &'a str) -> impl Iterator<Item = (&'a str, &'a User)> {
        self.users
            .iter()
            .filter(move |(_, user)| user.ranks.iter().any(|name| name == rank))
            .map(|(id, user)| (id.as_str(), user))
    }

    /// Whether nobody but the server console can manage anything yet.
    pub fn is_fresh(&self) -> bool {
        self.ranks.len() <= 1
    }
}

#[cfg(test)]
mod tests;
