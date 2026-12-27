//! Changes to the ranks and permissions, and who may make them.

use std::collections::BTreeSet;
use std::fmt;

use super::{Book, DEFAULT_RANK, Entries, Holder, Rank, User};

/// Who a change is made to, by the name or id the parsers of this module give.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    User(String),
    Rank(String),
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::User(id) => write!(f, "user {id}"),
            Self::Rank(name) => write!(f, "rank {name}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Set(Target, String, bool),
    Unset(Target, String),
    AddParent(Target, String),
    RemoveParent(Target, String),
    /// The only rank of a user.
    SetParent(String, String),
    /// Everything a user has, or the permissions of a rank.
    Clear(Target),
    Create(String),
    Delete(String),
    Title(String, String),
    Color(String, String),
    Weight(String, u8),
    Hidden(String, bool),
}

impl Change {
    pub fn target(&self) -> Target {
        match self {
            Self::Set(target, ..)
            | Self::Unset(target, _)
            | Self::AddParent(target, _)
            | Self::RemoveParent(target, _)
            | Self::Clear(target) => target.clone(),
            Self::SetParent(id, _) => Target::User(id.clone()),
            Self::Create(rank)
            | Self::Delete(rank)
            | Self::Title(rank, _)
            | Self::Color(rank, _)
            | Self::Weight(rank, _)
            | Self::Hidden(rank, _) => Target::Rank(rank.clone()),
        }
    }
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Set(target, permission, value) => {
                write!(f, "set {permission} to {value} for {target}")
            }
            Self::Unset(target, permission) => write!(f, "removed {permission} from {target}"),
            Self::AddParent(Target::User(id), rank) => write!(f, "gave rank {rank} to user {id}"),
            Self::RemoveParent(Target::User(id), rank) => {
                write!(f, "took rank {rank} from user {id}")
            }
            Self::AddParent(target, rank) => write!(f, "made {target} inherit from {rank}"),
            Self::RemoveParent(target, rank) => write!(f, "made {target} not inherit from {rank}"),
            Self::SetParent(id, rank) => write!(f, "made {rank} the only rank of user {id}"),
            Self::Clear(target) => write!(f, "cleared {target}"),
            Self::Create(rank) => write!(f, "created rank {rank}"),
            Self::Delete(rank) => write!(f, "deleted rank {rank}"),
            Self::Title(rank, title) => write!(f, "set the name of rank {rank} to \"{title}\""),
            Self::Color(rank, color) => write!(f, "set the color of rank {rank} to {color}"),
            Self::Weight(rank, weight) => write!(f, "set the weight of rank {rank} to {weight}"),
            Self::Hidden(rank, hidden) => write!(f, "set hidden of rank {rank} to {hidden}"),
        }
    }
}

/// Who makes a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Actor {
    /// The server console may do everything, so nobody can lock themselves out.
    Console,
    /// A plugin runs with the rights of the server.
    Plugin(String),
    Player {
        id: String,
        nickname: String,
        /// The weight they have on the server right now.
        weight: u8,
        /// A rank set only until they leave.
        instead: Option<String>,
    },
}

impl Actor {
    /// Without limits for the console and plugins.
    fn limits<'a>(&self, book: &'a Book) -> Option<(u8, Holder<'a>)> {
        match self {
            Self::Console | Self::Plugin(_) => None,
            Self::Player {
                id,
                weight,
                instead,
                ..
            } => Some((*weight, book.player(id, instead.as_deref()))),
        }
    }
}

impl fmt::Display for Actor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Console => f.write_str("Server console"),
            Self::Plugin(name) => write!(f, "Plugin {name}"),
            Self::Player { id, nickname, .. } => write!(f, "{nickname} ({id})"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Failure {
    /// The change makes no sense.
    #[error("{0}")]
    Invalid(String),
    /// The actor may not make it.
    #[error("{0}")]
    Refused(String),
    #[error("The permissions could not be saved: {0}")]
    Storage(String),
}

fn invalid<T>(text: impl Into<String>) -> Result<T, Failure> {
    Err(Failure::Invalid(text.into()))
}

fn refused<T>(text: impl Into<String>) -> Result<T, Failure> {
    Err(Failure::Refused(text.into()))
}

impl Book {
    /// The book after a change. The same book when it changes nothing.
    pub fn with(&self, change: &Change) -> Result<Self, Failure> {
        let mut next = self.clone();
        match change {
            Change::Set(target, permission, value) => {
                next.entries_mut(target)?.insert(permission.clone(), *value);
            }
            Change::Unset(target, permission) => {
                if next.entries_mut(target)?.remove(permission).is_none() {
                    return invalid(format!("{target} has no entry {permission}."));
                }
            }
            Change::AddParent(target, rank) => {
                self.known(rank)?;
                if matches!(target, Target::User(_)) && rank == DEFAULT_RANK {
                    return invalid(format!(
                        "Everybody without a rank has {DEFAULT_RANK} already."
                    ));
                }
                if *target == Target::Rank(rank.clone()) {
                    return invalid("A rank cannot inherit from itself.");
                }
                let parents = next.parents_mut(target)?;
                if !parents.contains(rank) {
                    parents.push(rank.clone());
                }
            }
            Change::RemoveParent(target, rank) => {
                let parents = next.parents_mut(target)?;
                let before = parents.len();
                parents.retain(|name| name != rank);
                if parents.len() == before {
                    return invalid(format!("{target} does not have rank {rank}."));
                }
            }
            Change::SetParent(id, rank) => {
                self.known(rank)?;
                next.users.entry(id.clone()).or_default().ranks = if rank == DEFAULT_RANK {
                    Vec::new()
                } else {
                    vec![rank.clone()]
                };
            }
            Change::Clear(Target::User(id)) => {
                if next.users.remove(id).is_none() {
                    return invalid(format!("User {id} has nothing."));
                }
            }
            Change::Clear(target) => next.entries_mut(target)?.clear(),
            Change::Create(name) => {
                if self.ranks.contains_key(name) {
                    return invalid(format!("Rank {name} exists already."));
                }
                let rank = Rank {
                    name: name.clone(),
                    ..Rank::default()
                };
                next.ranks.insert(name.clone(), rank);
            }
            Change::Delete(name) => {
                self.known(name)?;
                if name == DEFAULT_RANK {
                    return invalid(format!("Rank {DEFAULT_RANK} cannot be deleted."));
                }
                next.ranks.remove(name);
                for rank in next.ranks.values_mut() {
                    rank.parents.retain(|parent| parent != name);
                }
                for user in next.users.values_mut() {
                    user.ranks.retain(|rank| rank != name);
                }
            }
            Change::Title(name, title) => next.shown_mut(name)?.title = title.clone(),
            Change::Color(name, color) => next.shown_mut(name)?.color = color.clone(),
            Change::Weight(name, weight) => next.shown_mut(name)?.weight = *weight,
            Change::Hidden(name, hidden) => next.shown_mut(name)?.hidden = *hidden,
        }
        next.users
            .retain(|_, user| !(user.entries.is_empty() && user.ranks.is_empty()));
        Ok(next)
    }

    fn known(&self, rank: &str) -> Result<(), Failure> {
        match self.ranks.contains_key(rank) {
            true => Ok(()),
            false => invalid(format!("There is no rank {rank}.")),
        }
    }

    fn rank_mut(&mut self, name: &str) -> Result<&mut Rank, Failure> {
        self.known(name)?;
        Ok(self.ranks.entry(name.to_owned()).or_default())
    }

    /// A rank with a badge and a weight.
    fn shown_mut(&mut self, name: &str) -> Result<&mut Rank, Failure> {
        if name == DEFAULT_RANK {
            return invalid(format!(
                "Rank {DEFAULT_RANK} has weight 0 and is not shown in the game."
            ));
        }
        self.rank_mut(name)
    }

    fn entries_mut(&mut self, target: &Target) -> Result<&mut Entries, Failure> {
        Ok(match target {
            Target::User(id) => &mut self.users.entry(id.clone()).or_default().entries,
            Target::Rank(name) => &mut self.rank_mut(name)?.entries,
        })
    }

    fn parents_mut(&mut self, target: &Target) -> Result<&mut Vec<String>, Failure> {
        Ok(match target {
            Target::User(id) => &mut self.users.entry(id.clone()).or_default().ranks,
            Target::Rank(name) => &mut self.rank_mut(name)?.parents,
        })
    }

    /// Whether the actor may turn this book into `next`. Nobody changes what is equal to or above
    /// them, nor gives what they do not have, in whatever way it would come about.
    pub fn allows(&self, actor: &Actor, change: &Change, next: &Self) -> Result<(), Failure> {
        let Some((weight, holds)) = actor.limits(self) else {
            return Ok(());
        };
        let target = change.target();
        let theirs = match &target {
            Target::User(id) => self.weight_of(id),
            Target::Rank(name) => self.ranks.get(name).map_or(0, |rank| rank.weight),
        };
        // A rank set for the session may weigh more than what the book says about the actor.
        let own =
            matches!((&target, actor), (Target::User(a), Actor::Player { id: b, .. }) if a == b);
        if own {
            return refused("You cannot change yourself.");
        }
        if theirs >= weight {
            return refused(format!(
                "You cannot change {target}: its weight is {theirs} and yours is {weight}."
            ));
        }
        if let Change::Weight(name, new) = change
            && *new >= weight
        {
            return refused(format!(
                "You cannot give {name} a weight of {new}: yours is {weight}."
            ));
        }
        if let Change::AddParent(_, rank) | Change::SetParent(_, rank) = change {
            let given = self.ranks.get(rank).map_or(0, |rank| rank.weight);
            if given >= weight {
                return refused(format!(
                    "You cannot give rank {rank}: its weight is {given} and yours is {weight}."
                ));
            }
        }
        if let Change::Set(_, permission, true) = change
            && !holds.has_all(permission)
        {
            return refused(format!(
                "You cannot give {permission}: you do not have all of it yourself."
            ));
        }
        self.check_effects(weight, &holds, &target, next)
    }

    /// Removing a refusal or a rank can give something too, and a rank changes all who have it.
    fn check_effects(
        &self,
        weight: u8,
        holds: &Holder,
        target: &Target,
        next: &Self,
    ) -> Result<(), Failure> {
        let entries: BTreeSet<&String> = [self, next]
            .into_iter()
            .flat_map(|book| {
                let ranks = book.ranks.values().map(|rank: &Rank| &rank.entries);
                ranks.chain(book.users.values().map(|user: &User| &user.entries))
            })
            .flat_map(|entries| entries.keys())
            .collect();
        let everybody = match target {
            Target::User(id) => vec![Target::User(id.clone())],
            Target::Rank(name) => {
                // Only who has the rank, also by way of others, can gain or lose by it.
                let mut ranks: BTreeSet<&str> = self.inheriting(name);
                ranks.extend(next.inheriting(name));
                let has = |book: &Self, id: &str| {
                    book.ranks_of(id)
                        .iter()
                        .any(|rank| ranks.contains(rank.name.as_str()))
                };
                let users = self
                    .users
                    .keys()
                    .filter(|id| has(self, id) || has(next, id));
                users
                    .map(|id| Target::User(id.clone()))
                    .chain(ranks.iter().map(|name| Target::Rank((*name).to_owned())))
                    .collect()
            }
        };
        for target in everybody {
            let (before, after, theirs) = match &target {
                Target::Rank(name) => (
                    self.rank_holder(name),
                    next.rank_holder(name),
                    self.ranks.get(name).map_or(0, |rank| rank.weight),
                ),
                Target::User(id) => (
                    self.player(id, None),
                    next.player(id, None),
                    self.weight_of(id),
                ),
            };
            for entry in &entries {
                match (before.has(entry), after.has(entry)) {
                    (false, true) if !holds.has_all(entry) => {
                        return refused(format!(
                            "This would give {entry} to {target}, and you do not have all of it yourself."
                        ));
                    }
                    (true, false) if theirs >= weight && next.exists(&target) => {
                        return refused(format!(
                            "This would take {entry} from {target}, whose weight is {theirs} and yours is {weight}."
                        ));
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// The rank and every one that inherits from it, however far.
    fn inheriting<'a>(&'a self, name: &'a str) -> BTreeSet<&'a str> {
        let mut found = BTreeSet::from([name]);
        loop {
            let before = found.len();
            for rank in self.ranks.values() {
                if rank.parents.iter().any(|p| found.contains(p.as_str())) {
                    found.insert(&rank.name);
                }
            }
            if found.len() == before {
                return found;
            }
        }
    }

    fn exists(&self, target: &Target) -> bool {
        match target {
            Target::User(_) => true,
            Target::Rank(name) => self.ranks.contains_key(name),
        }
    }
}
