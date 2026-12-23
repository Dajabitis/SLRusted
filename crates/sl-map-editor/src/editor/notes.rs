//! What a load did and left out, as text for the admin.

use std::collections::BTreeMap;

/// What showing one object did.
#[derive(Debug, Default)]
pub(super) struct Shown {
    pub(super) rooms: usize,
    pub(super) spawned: usize,
    pub(super) skipped: BTreeMap<&'static str, usize>,
}

/// What a load left out.
#[derive(Debug, Default)]
pub(super) struct Notes {
    pub(super) spawned: usize,
    pub(super) skipped: BTreeMap<String, usize>,
    pub(super) no_room: usize,
    pub(super) problems: Vec<String>,
}

impl Notes {
    pub(super) fn add(&mut self, shown: Shown) {
        self.spawned += shown.spawned;
        self.no_room += usize::from(shown.rooms == 0);
        for (kind, count) in shown.skipped {
            *self.skipped.entry(kind.to_owned()).or_default() += count;
        }
    }
}

impl std::fmt::Display for Notes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, " ({} objects)", self.spawned)?;
        if !self.skipped.is_empty() {
            let list: Vec<_> = self
                .skipped
                .iter()
                .map(|(kind, count)| format!("{kind} x{count}"))
                .collect();
            write!(f, "\nNot supported yet: {}", list.join(", "))?;
        }
        if self.no_room > 0 {
            write!(
                f,
                "\n{} objects have no matching room on this map",
                self.no_room
            )?;
        }
        for problem in self.problems.iter().take(5) {
            write!(f, "\n{problem}")?;
        }
        if self.problems.len() > 5 {
            write!(f, "\n... and {} more problems", self.problems.len() - 5)?;
        }
        Ok(())
    }
}
