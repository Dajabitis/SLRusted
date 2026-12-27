//! Plugins ask and change the ranks and permissions of `perm`. The server decides, so the Remote
//! Admin and plugins of both kinds always get the same answer.

use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock, PoisonError};

use serde::{Deserialize, Serialize};
use sl_admin::PermStore;
use sl_admin::perm::{Actor, Book, Change, Target, describe, permission_name, rank_name, user_id};
use sl_game::admin::DeclaredPermission;
use slforge_host::game::Handle;

use super::super::{copy_player_buffer, resolve_player_v1, with_player_api};
use super::text_up_to;

const MOST_REQUEST: i32 = 4096;
/// A server with thousands of players in `perm` still fits.
const MOST_REPLY: i32 = 16 * 1024 * 1024;
const MOST_DECLARED: usize = 4096;
const MOST_DESCRIPTION: usize = 200;

/// Has its own lock, so questions about an id or a rank need neither the game nor its thread.
static STORE: OnceLock<PermStore> = OnceLock::new();
/// Permissions plugins told about, by name.
static DECLARED: Mutex<BTreeMap<String, DeclaredPermission>> = Mutex::new(BTreeMap::new());

/// The server opens the database once, before it loads plugins.
pub(crate) fn use_store(store: PermStore) {
    let _ = STORE.set(store);
}

/// What `perm permissions` lists.
pub(crate) fn declared() -> Vec<DeclaredPermission> {
    let declared = DECLARED.lock().unwrap_or_else(PoisonError::into_inner);
    declared.values().cloned().collect()
}

/// Who [`permission_check`] is asked about.
mod about {
    /// The player of the handle, with the rank they have right now.
    pub const PLAYER: i32 = 0;
    /// `<user id>\n<permission>`, also of somebody who is not here.
    pub const USER: i32 = 1;
    /// `<rank>\n<permission>`.
    pub const RANK: i32 = 2;
}

/// The user id, nickname and temporary rank behind a handle.
struct Asker {
    id: String,
    nickname: Option<String>,
    instead: Option<String>,
}

/// Needs a live game, unlike a question about an id or a rank. Otherwise the status to return.
fn asker(ctx: *mut (), handle: Handle) -> Result<Asker, i32> {
    let mut found = None;
    let status = with_player_api(ctx, false, |api| {
        let Some(conn) = resolve_player_v1(api, handle) else {
            return 2;
        };
        // SAFETY: with_player_api holds the context and the read permit.
        let session = unsafe { &*api.session };
        let id = session.player_user_id(conn).unwrap_or_default();
        let account = session.plugin_account(conn);
        found = Some(Asker {
            id: id.to_lowercase(),
            nickname: session
                .nickname(conn)
                .filter(|name| !name.is_empty())
                .map(str::to_owned),
            instead: account.and_then(|account| account.instead.clone()),
        });
        0
    });
    found.ok_or(status)
}

/// Writes 1 when the permission is given.
pub(super) unsafe extern "C" fn permission_check(
    ctx: *mut (),
    who: i32,
    handle: Handle,
    bytes: *const u8,
    len: i32,
    out: *mut i32,
) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let asker = match who {
            about::PLAYER => match asker(ctx, handle) {
                Ok(asker) => Some(asker),
                Err(status) => return status,
            },
            _ => None,
        };
        // SAFETY: the caller gives readable text.
        let Some(asked) = (unsafe { text_up_to(bytes, len, MOST_REQUEST) }) else {
            return 3;
        };
        let Some(store) = STORE.get().filter(|_| !out.is_null()) else {
            return 3;
        };
        let Some(given) = given(store, who, asker.as_ref(), &asked) else {
            return 3;
        };
        // SAFETY: the caller gives room for the answer.
        unsafe { out.write(i32::from(given)) };
        0
    }))
    .unwrap_or(5)
}

/// `None` for a question that makes no sense.
fn given(store: &PermStore, who: i32, asker: Option<&Asker>, asked: &str) -> Option<bool> {
    let (holder, permission) = match asker {
        Some(_) => ("", asked),
        None => asked.split_once('\n')?,
    };
    let Ok(permission) = permission_name(permission) else {
        // Nobody can have it.
        return Some(false);
    };
    let holder = holder.to_lowercase();
    Some(match (who, asker) {
        (about::PLAYER, Some(asker)) => {
            let name = asker.nickname.as_ref().unwrap_or(&asker.id);
            store.ask(name, &permission, |book| {
                book.player(&asker.id, asker.instead.as_deref())
            })
        }
        (about::USER, None) => store.ask(&holder, &permission, |book| book.player(&holder, None)),
        (about::RANK, None) => {
            let name = format!("rank {holder}");
            store.ask(&name, &permission, |book| book.rank_holder(&holder))
        }
        _ => return None,
    })
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Request {
    /// Everything the player of the handle is given.
    Given,
    User {
        id: String,
    },
    Ranks,
    /// What decides about a permission, in words.
    Explain {
        user: Option<String>,
        rank: Option<String>,
        permission: String,
    },
    Users,
    /// The changes since a revision.
    Changes {
        after: u64,
    },
    Declare {
        plugin: String,
        permission: String,
        about: String,
    },
    Change {
        plugin: String,
        #[serde(flatten)]
        change: Asked,
    },
}

#[derive(Deserialize)]
struct Asked {
    what: What,
    user: Option<String>,
    rank: Option<String>,
    /// The permission, the other rank or the text.
    #[serde(default)]
    value: String,
    #[serde(default)]
    on: bool,
    #[serde(default)]
    number: u8,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum What {
    Set,
    Unset,
    AddRank,
    RemoveRank,
    SetRank,
    Clear,
    Create,
    Delete,
    Name,
    Color,
    Weight,
    Hidden,
}

impl Asked {
    fn change(self) -> Result<Change, String> {
        let target = match (&self.user, &self.rank) {
            (Some(id), None) => Target::User(user_id(id)?),
            (None, Some(name)) => Target::Rank(rank_name(name)?),
            _ => return Err("Name either a user or a rank.".to_owned()),
        };
        let other = || rank_name(&self.value);
        Ok(match (self.what, target) {
            (What::Set, target) => Change::Set(target, permission_name(&self.value)?, self.on),
            (What::Unset, target) => Change::Unset(target, permission_name(&self.value)?),
            (What::AddRank, target) => Change::AddParent(target, other()?),
            (What::RemoveRank, target) => Change::RemoveParent(target, other()?),
            (What::Clear, target) => Change::Clear(target),
            (What::SetRank, Target::User(id)) => Change::SetParent(id, other()?),
            (What::Create, Target::Rank(name)) => Change::Create(name),
            (What::Delete, Target::Rank(name)) => Change::Delete(name),
            (What::Name, Target::Rank(name)) => Change::Title(name, self.value),
            (What::Color, Target::Rank(name)) => Change::Color(name, self.value),
            (What::Weight, Target::Rank(name)) => Change::Weight(name, self.number),
            (What::Hidden, Target::Rank(name)) => Change::Hidden(name, self.on),
            _ => return Err("This cannot be done to it.".to_owned()),
        })
    }
}

#[derive(Serialize)]
struct UserReply<'a> {
    id: &'a str,
    nickname: &'a str,
    ranks: Vec<&'a str>,
    permissions: &'a BTreeMap<String, bool>,
}

#[derive(Serialize)]
struct RankReply<'a> {
    name: &'a str,
    title: &'a str,
    color: &'a str,
    weight: u8,
    hidden: bool,
    inherits: &'a [String],
    permissions: &'a BTreeMap<String, bool>,
}

fn user_reply<'a>(book: &'a Book, id: &'a str) -> UserReply<'a> {
    static NOTHING: BTreeMap<String, bool> = BTreeMap::new();
    let user = book.users.get(id);
    UserReply {
        id,
        nickname: user.map_or("", |user| &user.nickname),
        ranks: book
            .ranks_of(id)
            .iter()
            .map(|rank| rank.name.as_str())
            .collect(),
        permissions: user.map_or(&NOTHING, |user| &user.entries),
    }
}

fn json(value: &impl Serialize) -> Result<String, String> {
    serde_json::to_string(value).map_err(|e| e.to_string())
}

fn answer(store: &PermStore, request: &str, player: Option<Asker>) -> Result<String, String> {
    let request: Request = serde_json::from_str(request).map_err(|e| e.to_string())?;
    let book = store.book();
    match request {
        Request::Given => {
            // Somebody who has left, or the server's own player.
            let Some(asker) = player else {
                return json(&[""; 0]);
            };
            json(&book.player(&asker.id, asker.instead.as_deref()).given())
        }
        Request::User { id } => json(&user_reply(&book, &user_id(&id)?)),
        Request::Explain {
            user,
            rank,
            permission,
        } => {
            let permission = permission_name(&permission)?;
            let holder = match (&user, &rank) {
                (Some(id), None) => book.player(&user_id(id)?, None),
                (None, Some(name)) => book.rank_holder(name),
                _ => return Err("Name either a user or a rank.".to_owned()),
            };
            json(&describe(holder.verdict(&permission).as_ref()))
        }
        Request::Users => {
            let users: Vec<_> = book.users.keys().map(|id| user_reply(&book, id)).collect();
            json(&users)
        }
        Request::Ranks => {
            let mut ranks: Vec<_> = book.ranks.values().collect();
            ranks.sort_by_key(|rank| std::cmp::Reverse(rank.weight));
            let ranks: Vec<_> = ranks
                .into_iter()
                .map(|rank| RankReply {
                    name: &rank.name,
                    title: &rank.title,
                    color: &rank.color,
                    weight: rank.weight,
                    hidden: rank.hidden,
                    inherits: &rank.parents,
                    permissions: &rank.entries,
                })
                .collect();
            json(&ranks)
        }
        Request::Changes { after } => json(&store.changes(after)),
        Request::Declare {
            plugin,
            permission,
            about,
        } => {
            let permission = permission_name(&permission)?;
            let mut declared = DECLARED.lock().unwrap_or_else(PoisonError::into_inner);
            if declared.len() < MOST_DECLARED {
                let about = about.chars().filter(|c| !c.is_control());
                let about = about.take(MOST_DESCRIPTION).collect();
                let known = DeclaredPermission {
                    name: permission.clone(),
                    plugin,
                    about,
                };
                declared.insert(permission, known);
            }
            json(&true)
        }
        Request::Change { plugin, change } => {
            let changed = store.change(&Actor::Plugin(plugin), &change.change()?, None);
            json(&changed.map_err(|e| e.to_string())?)
        }
    }
}

/// Answers a [`Request`] with `+` and JSON, or `-` and what is wrong. A reply that does not fit
/// tells its size; only questions get long ones, so nothing is changed twice. Works before the map
/// is ready, except for [`Request::Given`].
pub(super) unsafe extern "C" fn permission_request(
    ctx: *mut (),
    handle: Handle,
    bytes: *const u8,
    len: i32,
    out: *mut u8,
    cap: i32,
    count: *mut i32,
) -> i32 {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // Zero for a request that is about nobody here.
        let player = (handle.id != 0).then(|| asker(ctx, handle).ok()).flatten();
        // SAFETY: the caller gives readable text.
        let request = unsafe { text_up_to(bytes, len, MOST_REQUEST) };
        let (Some(request), Some(store)) = (request, STORE.get()) else {
            return 3;
        };
        if count.is_null() || out.is_null() || !(MOST_REQUEST..=MOST_REPLY).contains(&cap) {
            return 3;
        }
        let reply = match answer(store, &request, player) {
            Ok(reply) => format!("+{reply}"),
            Err(error) => {
                let error: String = error.chars().take(500).collect();
                format!("-{error}")
            }
        };
        // SAFETY: the caller gives room for `cap` bytes and a count.
        unsafe { copy_player_buffer(reply.as_bytes(), out, cap, count, MOST_REPLY) }
    }))
    .unwrap_or(5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugins_change_and_read_what_the_commands_do() {
        let folder = std::env::temp_dir().join(format!("sl-perm-plugin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let store = PermStore::open(&folder.join("permissions.db")).unwrap();
        let ask = |request: &str| answer(&store, request, None);
        let change = |rest: &str| ask(&format!(r#"{{"op":"change","plugin":"Shop",{rest}}}"#));
        let id = "76561198000000001@steam";
        assert_eq!(change(r#""what":"create","rank":"VIP""#).unwrap(), "true");
        assert_eq!(
            change(r#""what":"weight","rank":"vip","number":9"#).unwrap(),
            "true"
        );
        assert_eq!(
            change(r#""what":"set","rank":"vip","value":"Shop.Buy","on":true"#).unwrap(),
            "true"
        );
        let give = format!(r#""what":"add_rank","user":"{id}","value":"vip""#);
        assert_eq!(change(&give).unwrap(), "true");
        assert_eq!(change(&give).unwrap(), "false", "nothing changed");
        assert!(change(r#""what":"create","user":"76561198000000001@steam""#).is_err());
        assert!(change(r#""what":"set","value":"a.b","on":true"#).is_err());
        assert!(ask("{}").is_err() && ask("nonsense").is_err());

        let user = ask(&format!(r#"{{"op":"user","id":"{id}"}}"#)).unwrap();
        assert!(user.contains(r#""ranks":["vip"]"#), "{user}");
        let ranks = ask(r#"{"op":"ranks"}"#).unwrap();
        assert!(
            ranks.contains(r#""permissions":{"shop.buy":true}"#),
            "{ranks}"
        );
        let asker = |instead: Option<&str>| Asker {
            id: id.to_owned(),
            nickname: None,
            instead: instead.map(str::to_owned),
        };
        let all = answer(&store, r#"{"op":"given"}"#, Some(asker(None)));
        assert_eq!(all.unwrap(), r#"["shop.buy"]"#);
        let mine = |instead| {
            let asker = asker(instead);
            given(&store, about::PLAYER, Some(&asker), "Shop.Buy")
        };
        assert_eq!(
            (mine(None), mine(Some("default"))),
            (Some(true), Some(false))
        );

        // Without a live game, as while plugins start.
        let ask_by_name = |who, asked: &str| {
            let mut out = -1;
            let none = Handle::default();
            let (text, len) = (asked.as_ptr(), asked.len() as i32);
            // SAFETY: the text and the answer live through the call.
            let status =
                unsafe { permission_check(std::ptr::null_mut(), who, none, text, len, &mut out) };
            (status, out)
        };
        use_store(store.clone());
        let by_id = format!("{id}\nshop.buy");
        assert_eq!(ask_by_name(about::USER, &by_id), (0, 1));
        assert_eq!(ask_by_name(about::RANK, "VIP\nshop.sell"), (0, 0));
        assert_eq!(ask_by_name(about::RANK, "shop.buy").0, 3);
        assert_ne!(ask_by_name(about::PLAYER, "shop.buy").0, 0);
        let changes = ask(r#"{"op":"changes","after":4}"#).unwrap();
        assert!(
            changes.contains(id) && changes.contains("gave rank vip"),
            "{changes}"
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
