//! `SLForge/permissions.db`, shared by the servers of all ports on one machine.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};

use super::{Actor, Book, Change, Entries, Failure, Holder, Rank, Target, User, Verdict};

/// How long a change waits for the server of another port to finish its own.
const WAIT_FOR_OTHERS: Duration = Duration::from_secs(2);
/// How often changes made by the servers of other ports are looked for.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// `PRAGMA user_version` of the tables below.
const SCHEMA_VERSION: i64 = 1;
/// `PRAGMA application_id`: "SLRp".
const APPLICATION_ID: i64 = 0x534C_5270;
const LOG_KEPT: i64 = 10_000;
/// The same question is shown by `perm verbose` once in this time.
const VERBOSE_AGAIN: Duration = Duration::from_secs(5);
const VERBOSE_KEPT: usize = 200;
const NEWS_KEPT: usize = 200;

const SCHEMA: &str = "
CREATE TABLE ranks (
    name TEXT PRIMARY KEY, title TEXT NOT NULL, color TEXT NOT NULL,
    weight INTEGER NOT NULL, hidden INTEGER NOT NULL
) WITHOUT ROWID;
CREATE TABLE users (id TEXT PRIMARY KEY, nickname TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE entries (
    kind TEXT NOT NULL, holder TEXT NOT NULL, permission TEXT NOT NULL, value INTEGER NOT NULL,
    PRIMARY KEY (kind, holder, permission)
) WITHOUT ROWID;
CREATE TABLE parents (
    kind TEXT NOT NULL, holder TEXT NOT NULL, position INTEGER NOT NULL, rank TEXT NOT NULL,
    PRIMARY KEY (kind, holder, position)
) WITHOUT ROWID;
CREATE TABLE log (
    id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, actor TEXT NOT NULL,
    kind TEXT NOT NULL, holder TEXT NOT NULL, text TEXT NOT NULL, refused INTEGER NOT NULL
);
INSERT INTO ranks VALUES ('default', '', '', 0, 0);
";

const USER: &str = "user";
const RANK: &str = "rank";

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("{0}")]
    Sql(#[from] rusqlite::Error),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Unusable(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    /// Seconds since 1970, UTC.
    pub at: i64,
    pub actor: String,
    pub text: String,
    pub refused: bool,
}

/// Which lines of the log to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogOf {
    Everything,
    Only(Target),
}

struct State {
    db: Connection,
    book: Arc<Book>,
    /// `PRAGMA data_version`, which moves when another connection writes.
    seen: i64,
    looked: Instant,
    /// Moves with every change of the book.
    revision: u64,
    verbose: bool,
    asked: VecDeque<(String, Instant)>,
    questions: Vec<String>,
    news: VecDeque<News>,
}

/// A change plugins may want to hear of.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct News {
    pub revision: u64,
    pub user: Option<String>,
    pub rank: Option<String>,
    /// Empty when much changed at once: a backup, or the server of another port.
    pub text: String,
}

struct Shared {
    path: PathBuf,
    state: Mutex<State>,
}

/// The open database. Clones share it.
#[derive(Clone)]
pub struct PermStore(Arc<Shared>);

impl std::fmt::Debug for PermStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("PermStore").field(&self.0.path).finish()
    }
}

fn kind_of(target: &Target) -> (&'static str, &str) {
    match target {
        Target::User(id) => (USER, id),
        Target::Rank(name) => (RANK, name),
    }
}

fn data_version(db: &Connection) -> rusqlite::Result<i64> {
    db.query_row("PRAGMA data_version", [], |row| row.get(0))
}

/// Whether the file is one of ours, and creates the tables in an empty one.
fn prepare(db: &mut Connection, create: bool) -> Result<(), StoreError> {
    let tx = db.transaction_with_behavior(if create {
        TransactionBehavior::Immediate
    } else {
        TransactionBehavior::Deferred
    })?;
    let number = |name: &str| tx.query_row(&format!("PRAGMA {name}"), [], |r| r.get::<_, i64>(0));
    let (version, application) = (number("user_version")?, number("application_id")?);
    let tables: i64 = tx.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))?;
    if create && version == 0 && tables == 0 {
        tx.execute_batch(SCHEMA)?;
        tx.pragma_update(None, "application_id", APPLICATION_ID)?;
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    } else if application != APPLICATION_ID {
        return Err(StoreError::Unusable(
            "it is not a permission database".into(),
        ));
    } else if version != SCHEMA_VERSION {
        return Err(StoreError::Unusable(format!(
            "it has version {version}, and this server knows {SCHEMA_VERSION}"
        )));
    }
    tx.commit()?;
    Ok(())
}

fn read_book(db: &Connection) -> rusqlite::Result<Book> {
    let mut book = Book::default();
    let mut ranks = db.prepare_cached("SELECT name, title, color, weight, hidden FROM ranks")?;
    let ranks = ranks.query_map([], |row| {
        Ok(Rank {
            name: row.get(0)?,
            title: row.get(1)?,
            color: row.get(2)?,
            weight: row.get(3)?,
            hidden: row.get(4)?,
            ..Rank::default()
        })
    })?;
    for rank in ranks {
        let rank = rank?;
        book.ranks.insert(rank.name.clone(), rank);
    }
    let mut users = db.prepare_cached("SELECT id, nickname FROM users")?;
    let users = users.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    for user in users {
        let (id, nickname): (String, String) = user?;
        let user = User {
            nickname,
            ..User::default()
        };
        book.users.insert(id, user);
    }
    let mut entries = db.prepare_cached("SELECT kind, holder, permission, value FROM entries")?;
    let mut rows = entries.query([])?;
    while let Some(row) = rows.next()? {
        let (kind, holder): (String, String) = (row.get(0)?, row.get(1)?);
        let entries: Option<&mut Entries> = if kind == USER {
            book.users.get_mut(&holder).map(|user| &mut user.entries)
        } else {
            book.ranks.get_mut(&holder).map(|rank| &mut rank.entries)
        };
        if let Some(entries) = entries {
            entries.insert(row.get(2)?, row.get(3)?);
        }
    }
    let mut parents = db
        .prepare_cached("SELECT kind, holder, rank FROM parents ORDER BY kind, holder, position")?;
    let mut rows = parents.query([])?;
    while let Some(row) = rows.next()? {
        let (kind, holder): (String, String) = (row.get(0)?, row.get(1)?);
        let parents = if kind == USER {
            book.users.get_mut(&holder).map(|user| &mut user.ranks)
        } else {
            book.ranks.get_mut(&holder).map(|rank| &mut rank.parents)
        };
        if let Some(parents) = parents {
            parents.push(row.get(2)?);
        }
    }
    Ok(book)
}

fn erase(tx: &Transaction, kind: &str, holder: &str) -> rusqlite::Result<()> {
    for table in ["entries", "parents"] {
        tx.prepare_cached(&format!(
            "DELETE FROM {table} WHERE kind = ? AND holder = ?"
        ))?
        .execute([kind, holder])?;
    }
    Ok(())
}

fn write_holder(
    tx: &Transaction,
    kind: &str,
    holder: &str,
    entries: &Entries,
    parents: &[String],
) -> rusqlite::Result<()> {
    erase(tx, kind, holder)?;
    for (permission, value) in entries {
        tx.prepare_cached("INSERT INTO entries VALUES (?, ?, ?, ?)")?
            .execute(params![kind, holder, permission, value])?;
    }
    for (position, rank) in parents.iter().enumerate() {
        tx.prepare_cached("INSERT INTO parents VALUES (?, ?, ?, ?)")?
            .execute(params![kind, holder, position, rank])?;
    }
    Ok(())
}

/// Writes only what differs between the books.
fn write_book(tx: &Transaction, before: &Book, after: &Book) -> rusqlite::Result<()> {
    for name in before
        .ranks
        .keys()
        .filter(|n| !after.ranks.contains_key(*n))
    {
        erase(tx, RANK, name)?;
        tx.execute("DELETE FROM ranks WHERE name = ?", [name])?;
    }
    for id in before
        .users
        .keys()
        .filter(|id| !after.users.contains_key(*id))
    {
        erase(tx, USER, id)?;
        tx.execute("DELETE FROM users WHERE id = ?", [id])?;
    }
    for (name, rank) in &after.ranks {
        if before.ranks.get(name) != Some(rank) {
            tx.execute(
                "INSERT OR REPLACE INTO ranks VALUES (?, ?, ?, ?, ?)",
                params![name, rank.title, rank.color, rank.weight, rank.hidden],
            )?;
            write_holder(tx, RANK, name, &rank.entries, &rank.parents)?;
        }
    }
    for (id, user) in &after.users {
        if before.users.get(id) != Some(user) {
            tx.execute(
                "INSERT OR REPLACE INTO users VALUES (?, ?)",
                [id, &user.nickname],
            )?;
            write_holder(tx, USER, id, &user.entries, &user.ranks)?;
        }
    }
    Ok(())
}

fn write_log(
    tx: &Transaction,
    actor: &Actor,
    (kind, holder): (&str, &str),
    text: &str,
    refused: bool,
) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO log (at, actor, kind, holder, text, refused) VALUES (?, ?, ?, ?, ?, ?)",
        params![
            chrono::Utc::now().timestamp(),
            actor.to_string(),
            kind,
            holder,
            text,
            refused
        ],
    )?;
    tx.execute(
        "DELETE FROM log WHERE id <= (SELECT max(id) FROM log) - ?",
        [LOG_KEPT],
    )?;
    Ok(())
}

fn storage(error: impl std::fmt::Display) -> Failure {
    Failure::Storage(error.to_string())
}

impl PermStore {
    /// Opens the file, and creates it when there is none.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut db = Connection::open(path)?;
        db.busy_timeout(WAIT_FOR_OTHERS)?;
        prepare(&mut db, true)?;
        let state = State {
            seen: data_version(&db)?,
            book: Arc::new(read_book(&db)?),
            db,
            looked: Instant::now(),
            revision: 1,
            verbose: false,
            asked: VecDeque::new(),
            questions: Vec::new(),
            news: VecDeque::new(),
        };
        Ok(Self(Arc::new(Shared {
            path: path.to_owned(),
            state: Mutex::new(state),
        })))
    }

    pub fn path(&self) -> &Path {
        &self.0.path
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // A change is all or nothing in the database, so a panic leaves nothing half done.
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn book(&self) -> Arc<Book> {
        self.state().book.clone()
    }

    pub fn revision(&self) -> u64 {
        self.state().revision
    }

    /// The changes after a revision, oldest first.
    pub fn changes(&self, after: u64) -> Vec<News> {
        let state = self.state();
        let new = state.news.iter().take_while(|news| news.revision > after);
        let mut new: Vec<_> = new.cloned().collect();
        new.reverse();
        new
    }

    /// Reads what the servers of other ports changed, at most once a second.
    pub fn poll(&self) -> Result<(), StoreError> {
        let mut state = self.state();
        if state.looked.elapsed() < LOOK_EVERY {
            return Ok(());
        }
        state.looked = Instant::now();
        let version = data_version(&state.db)?;
        if version != state.seen {
            state.read()?;
            state.seen = version;
        }
        Ok(())
    }

    /// Reads everything again right away.
    pub fn reload(&self) -> Result<(), StoreError> {
        self.state().read()
    }

    /// Makes a change if the actor may, and logs it either way. False when there was nothing to
    /// change.
    pub fn change(
        &self,
        actor: &Actor,
        change: &Change,
        nickname: Option<&str>,
    ) -> Result<bool, Failure> {
        let mut state = self.state();
        let tx = state
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        // The server of another port may have written since.
        let before = read_book(&tx).map_err(storage)?;
        let mut after = before.with(change)?;
        let target = change.target();
        if let Err(refusal) = before.allows(actor, change, &after) {
            let text = format!("tried: {change}");
            write_log(&tx, actor, kind_of(&target), &text, true).map_err(storage)?;
            tx.commit().map_err(storage)?;
            return Err(refusal);
        }
        if after == before {
            return Ok(false);
        }
        if let (Target::User(id), Some(nickname)) = (&target, nickname)
            && let Some(user) = after.users.get_mut(id)
        {
            nickname.clone_into(&mut user.nickname);
        }
        write_book(&tx, &before, &after).map_err(storage)?;
        write_log(&tx, actor, kind_of(&target), &change.to_string(), false).map_err(storage)?;
        tx.commit().map_err(storage)?;
        state.replace(after, Some(change));
        Ok(true)
    }

    /// Whether the actor could make a change, for commands that do the same without keeping it.
    /// A refusal is logged.
    pub fn may(&self, actor: &Actor, change: &Change) -> Result<(), Failure> {
        let mut state = self.state();
        let book = state.book.clone();
        let verdict = book.allows(actor, change, &book.with(change)?);
        if verdict.is_err() {
            let tx = state.db.transaction().map_err(storage)?;
            let text = format!("tried until they leave: {change}");
            write_log(&tx, actor, kind_of(&change.target()), &text, true).map_err(storage)?;
            tx.commit().map_err(storage)?;
        }
        verdict
    }

    /// The newest lines of the log, newest first.
    pub fn log(&self, of: &LogOf, count: usize) -> Result<Vec<LogLine>, StoreError> {
        let state = self.state();
        let (kind, holder) = match of {
            LogOf::Everything => (None, None),
            LogOf::Only(target) => {
                let (kind, holder) = kind_of(target);
                (Some(kind), Some(holder))
            }
        };
        let mut lines = state.db.prepare_cached(
            "SELECT at, actor, text, refused FROM log
             WHERE ?1 IS NULL OR (kind = ?1 AND holder = ?2) ORDER BY id DESC LIMIT ?3",
        )?;
        let lines = lines.query_map(params![kind, holder, count], |row| {
            Ok(LogLine {
                at: row.get(0)?,
                actor: row.get(1)?,
                text: row.get(2)?,
                refused: row.get(3)?,
            })
        })?;
        Ok(lines.collect::<Result<_, _>>()?)
    }

    fn backup(&self, name: &str) -> Result<PathBuf, StoreError> {
        let fits = (1..=64).contains(&name.len())
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        if !fits {
            return Err(StoreError::Unusable(
                "a backup's name has up to 64 letters, digits, _ and -".into(),
            ));
        }
        let folder = self.0.path.with_file_name("permissions-backup");
        Ok(folder.join(format!("{name}.db")))
    }

    /// Copies the whole database, also while it is in use.
    pub fn export(&self, name: &str) -> Result<PathBuf, StoreError> {
        let path = self.backup(name)?;
        if path.exists() {
            return Err(StoreError::Unusable(format!(
                "there is a backup {name} already"
            )));
        }
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        self.state()
            .db
            .execute("VACUUM INTO ?", [path.to_string_lossy()])?;
        Ok(path)
    }

    /// Replaces all ranks and players with those of a backup. The log stays. Returns the backup
    /// made of what was there before.
    pub fn import(&self, actor: &Actor, name: &str) -> Result<PathBuf, StoreError> {
        let path = self.backup(name)?;
        if !path.exists() {
            return Err(StoreError::Unusable(format!("there is no backup {name}")));
        }
        let mut from = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        prepare(&mut from, false)?;
        let checked: Option<String> = from
            .query_row("PRAGMA quick_check", [], |row| row.get(0))
            .optional()?;
        if checked.as_deref() != Some("ok") {
            return Err(StoreError::Unusable(format!("backup {name} is damaged")));
        }
        self.load(actor, read_book(&from)?, &format!("imported {name}"))
    }

    /// The same with the ranks and players of a line, see [`Book::from_line`].
    pub fn import_line(&self, actor: &Actor, book: Book) -> Result<PathBuf, StoreError> {
        self.load(actor, book, "imported a line")
    }

    fn load(&self, actor: &Actor, after: Book, text: &str) -> Result<PathBuf, StoreError> {
        let now = chrono::Utc::now().format("%Y%m%d-%H%M%S-%3f");
        let saved = self.export(&format!("before-import-{now}"))?;
        let mut state = self.state();
        let tx = state
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let before = read_book(&tx)?;
        write_book(&tx, &before, &after)?;
        write_log(&tx, actor, ("", ""), text, false)?;
        tx.commit()?;
        state.replace(after, None);
        Ok(saved)
    }

    /// `perm verbose`: whether to remember what plugins ask.
    pub fn set_verbose(&self, on: bool) {
        let mut state = self.state();
        state.verbose = on;
        state.asked.clear();
        state.questions.clear();
    }

    /// What plugins asked since the last call.
    pub fn take_questions(&self) -> Vec<String> {
        std::mem::take(&mut self.state().questions)
    }

    /// The answer to a plugin.
    pub fn ask(&self, who: &str, permission: &str, holder: impl Fn(&Book) -> Holder<'_>) -> bool {
        let mut state = self.state();
        let book = state.book.clone();
        let verdict = holder(&book).verdict(permission);
        if state.verbose {
            state.note(who, permission, verdict.as_ref());
        }
        verdict.is_some_and(|v| v.given)
    }
}

impl State {
    fn read(&mut self) -> Result<(), StoreError> {
        let book = read_book(&self.db)?;
        if book != *self.book {
            self.replace(book, None);
        }
        Ok(())
    }

    fn replace(&mut self, book: Book, change: Option<&Change>) {
        self.book = Arc::new(book);
        self.revision += 1;
        let (user, rank) = match change.map(Change::target) {
            Some(Target::User(id)) => (Some(id), None),
            Some(Target::Rank(name)) => (None, Some(name)),
            None => (None, None),
        };
        self.news.truncate(NEWS_KEPT - 1);
        self.news.push_front(News {
            revision: self.revision,
            user,
            rank,
            text: change.map(Change::to_string).unwrap_or_default(),
        });
    }

    fn note(&mut self, who: &str, permission: &str, verdict: Option<&Verdict>) {
        let line = format!("{who} asked for {permission}: {}", describe(verdict));
        while self
            .asked
            .front()
            .is_some_and(|(_, at)| at.elapsed() > VERBOSE_AGAIN)
        {
            self.asked.pop_front();
        }
        if self.asked.len() < VERBOSE_KEPT && !self.asked.iter().any(|(old, _)| *old == line) {
            self.asked.push_back((line.clone(), Instant::now()));
            self.questions.push(line);
        }
    }
}

/// "yes, `x.*` of rank vip".
pub(super) fn describe(verdict: Option<&Verdict>) -> String {
    let Some(verdict) = verdict else {
        return "no, nothing gives it".to_owned();
    };
    let source = match &verdict.rank {
        Some(rank) => format!("rank {rank}"),
        None => "the player's own".to_owned(),
    };
    let answer = if verdict.given { "yes" } else { "no" };
    format!("{answer}, {} = {} ({source})", verdict.entry, verdict.given)
}
