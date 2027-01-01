//! `perm`: ranks and permissions, for the Remote Admin and the server console. Who may change what
//! is decided by [`sl_admin::perm::Book::allows`].

use chrono::DateTime;
use sl_admin::PermStore;
use sl_admin::logs::{LogType, Module};
use sl_admin::perm::{
    Actor, Book, Change, DEFAULT_RANK, Entries, Holder, LogOf, MAP_EDITOR, MAP_EDITOR_COMMANDS,
    RA_ALL, RA_PREFIX, Target, User, describe, is_line, map_editor_permission, permission_name,
    rank_name, user_id,
};
use sl_admin::permissions::perm as ra;

use crate::admin::{Ctx, Outcome, Sender};

type Answer = Result<String, String>;

const LOG_SHOWN: usize = 30;
const MAX_TITLE: usize = 64;

const HELP: &str = "Ranks and permissions:
perm user <id> info | clear
perm user <id> permission set <permission> true/false
perm user <id> permission unset | check <permission>
perm user <id> parent set | add | remove <rank>
perm group <rank> info | listmembers | clear
perm group <rank> permission set <permission> true/false
perm group <rank> permission unset | check <permission>
perm group <rank> parent add | remove <rank>
perm group <rank> setname <text> | setcolor <color> | setweight <0-255> | sethidden true/false
perm creategroup <rank> | deletegroup <rank> | listgroups
perm search <permission>
perm permissions [text]
perm log [user <id> | group <rank>]
perm verbose on/off
perm export <name> | import <name> confirm | reload
perm export line | import <line> confirm
<id> is 76561198000000000@steam, 123456789012345678@discord, or the number of a player on the server.
Remote Admin permissions start with ra., such as ra.Noclip, and ra.* is all of them.";

/// The page that changes an exported line in the browser.
const EDITOR: &str = "https://dajabitis.github.io/SLRusted-PermEditor/";

const FIRST_STEPS: &str =
    "There are no ranks yet, so nobody has access to the Remote Admin. In this console type:
perm creategroup owner
perm group owner setweight 100
perm group owner setname OWNER
perm group owner permission set ra.* true
perm group owner permission set .* true
perm user YOUR_STEAMID@steam parent set owner
Ranks and members in config_remoteadmin.txt and permissions.json are not used.";

/// What the server console says while there is no rank.
pub fn first_steps(book: &Book) -> Option<&'static str> {
    book.is_fresh().then_some(FIRST_STEPS)
}

/// Who a command comes from. A command run in somebody else's name changes nothing.
pub(super) fn actor(ctx: &Ctx, sender: &Sender) -> Result<Actor, String> {
    if ctx.roles.query_delegation().is_some() {
        return Err("Permissions cannot be changed in the name of somebody else.".to_owned());
    }
    match sender {
        _ if sender.full_permissions() => Ok(Actor::Console),
        Sender::Player(conn) => {
            let (id, instead) = ctx.rank_holder(*conn);
            Ok(Actor::Player {
                id,
                nickname: ctx.player_nickname(*conn),
                weight: ctx.kick_power(sender),
                instead,
            })
        }
        _ => Err("This query client does not have all permissions.".to_owned()),
    }
}

pub(super) fn command(args: &[&str], sender: &Sender, ctx: &mut Ctx, store: &PermStore) -> Outcome {
    if let Err(e) = ctx.check_permission(sender, ra::PERMISSIONS_MANAGEMENT) {
        return (false, e);
    }
    let words: Vec<String> = args.iter().map(|word| word.to_lowercase()).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let answer = match words.as_slice() {
        [] | ["help", ..] => Ok(HELP.to_owned()),
        ["user", who, rest @ ..] => user(ctx, sender, store, who, rest),
        ["group", rank, rest @ ..] => {
            // The name of a rank keeps its capital letters.
            let text = args.get(3..).unwrap_or_default().join(" ");
            group(ctx, sender, store, rank, rest, &text)
        }
        ["creategroup", rank] => rank_name(rank).and_then(|rank| {
            let next = format!("Give it a weight: perm group {rank} setweight 10");
            change(ctx, sender, store, Change::Create(rank)).map(|done| format!("{done}\n{next}"))
        }),
        ["deletegroup", rank, confirm @ ..] => delete(ctx, sender, store, rank, confirm),
        ["listgroups"] => Ok(list_ranks(&store.book())),
        ["search", permission] => {
            known_permission(ctx, permission).map(|permission| search(&store.book(), &permission))
        }
        ["permissions", part @ ..] => Ok(declared(ctx, part.first().copied().unwrap_or_default())),
        ["log"] => log(store, &LogOf::Everything),
        ["log", "user", who] => {
            player(ctx, who).and_then(|(id, _)| log(store, &LogOf::Only(Target::User(id))))
        }
        ["log", "group", rank] => log(store, &LogOf::Only(Target::Rank((*rank).to_owned()))),
        ["verbose", on @ ("on" | "off")] => {
            let on = *on == "on";
            store.set_verbose(on);
            ctx.roles.verbose_to = on.then(|| sender.clone());
            Ok(format!(
                "Questions of plugins are {} shown.",
                if on { "now" } else { "no longer" }
            ))
        }
        ["export", "line"] => export_line(ctx, sender, store),
        ["export", name] => match store.export(name) {
            Ok(path) => Ok(format!("Saved to {}", path.display())),
            Err(e) => Err(format!("The backup could not be made: {e}.")),
        },
        // The line keeps its capital letters.
        ["import", name, confirm @ ..] if is_line(name) => {
            import_line(ctx, sender, store, args[1], confirm)
        }
        ["import", name, confirm @ ..] => import(ctx, sender, store, name, confirm),
        ["reload"] => match store.reload() {
            Ok(()) => Ok("Permissions were read again.".to_owned()),
            Err(e) => Err(format!("The permissions could not be read: {e}.")),
        },
        _ => Err("Unknown or incomplete command. Type \"perm help\".".to_owned()),
    };
    match answer {
        Ok(text) => (true, text),
        Err(text) => (false, text),
    }
}

/// An id, or the number of a player who is on the server, with the nickname if known.
fn player(ctx: &Ctx, text: &str) -> Result<(String, Option<String>), String> {
    if text.len() < 6
        && let Ok(number) = text.parse::<i32>()
    {
        let conn = ctx.by_player_id(number);
        let conn = conn.ok_or_else(|| format!("There is no player with number {number}."))?;
        let id = user_id(ctx.auth.user_id(conn).unwrap_or_default())?;
        return Ok((id, Some(ctx.player_nickname(conn))));
    }
    let id = user_id(text)?;
    let conn = ctx.join_order.iter().copied().find(|conn| {
        let known = ctx.auth.user_id(*conn);
        known.is_some_and(|known| known.eq_ignore_ascii_case(&id))
    });
    Ok((id, conn.map(|conn| ctx.player_nickname(conn))))
}

/// A permission, which the Remote Admin has to know when it is one of its own.
fn known_permission(ctx: &Ctx, text: &str) -> Result<String, String> {
    let permission = permission_name(text)?;
    let known = &ctx.data.permissions;
    match permission.strip_prefix(RA_PREFIX) {
        Some(_)
            if permission
                .strip_prefix(MAP_EDITOR)
                .and_then(|command| command.strip_prefix('.'))
                .is_some_and(|name| name == "*" || MAP_EDITOR_COMMANDS.contains(&name)) =>
        {
            Ok(permission)
        }
        Some(name) if permission != RA_ALL => {
            if known
                .permissions()
                .iter()
                .any(|(n, _)| n.eq_ignore_ascii_case(name))
            {
                Ok(permission)
            } else {
                let names = known
                    .permissions()
                    .iter()
                    .map(|(n, _)| format!("{RA_PREFIX}{n}"));
                Err(format!(
                    "The Remote Admin has no permission {permission}. It has: {}",
                    names.collect::<Vec<_>>().join(", ")
                ))
            }
        }
        _ => Ok(permission),
    }
}

fn truth(text: &str) -> Result<bool, String> {
    text.parse()
        .map_err(|_| format!("Write true or false instead of \"{text}\"."))
}

fn change(ctx: &mut Ctx, sender: &Sender, store: &PermStore, change: Change) -> Answer {
    change_named(ctx, sender, store, change, None)
}

fn change_named(
    ctx: &mut Ctx,
    sender: &Sender,
    store: &PermStore,
    change: Change,
    nickname: Option<&str>,
) -> Answer {
    let actor = actor(ctx, sender)?;
    let changed = store
        .change(&actor, &change, nickname)
        .map_err(|e| e.to_string())?;
    if !changed {
        return Ok("It is like that already.".to_owned());
    }
    let text = format!("{actor} {change}.");
    ctx.server_log(
        Module::Permissions,
        &text,
        LogType::RemoteAdminActivityGameChanging,
    );
    Ok(format!("Done: {change}."))
}

fn user(ctx: &mut Ctx, sender: &Sender, store: &PermStore, who: &str, rest: &[&str]) -> Answer {
    let (id, nickname) = player(ctx, who)?;
    let target = Target::User(id.clone());
    let asked = match *rest {
        [] | ["info"] => return Ok(user_info(&store.book(), &id, nickname.as_deref())),
        ["permission", "check", permission] => {
            let permission = known_permission(ctx, permission)?;
            return Ok(check(&store.book().player(&id, None), &target, &permission));
        }
        ["parent", "set", rank] => Change::SetParent(id, rank.to_owned()),
        ["clear"] => Change::Clear(target),
        _ => shared_change(ctx, target, rest)?,
    };
    change_named(ctx, sender, store, asked, nickname.as_deref())
}

/// What a user and a rank have in common.
fn shared_change(ctx: &Ctx, target: Target, rest: &[&str]) -> Result<Change, String> {
    Ok(match *rest {
        ["permission", "set", permission, value] => {
            Change::Set(target, known_permission(ctx, permission)?, truth(value)?)
        }
        // An entry of a permission that is gone can still be removed.
        ["permission", "unset", permission] => Change::Unset(target, permission_name(permission)?),
        ["parent", "add", rank] => Change::AddParent(target, rank.to_owned()),
        ["parent", "remove", rank] => Change::RemoveParent(target, rank.to_owned()),
        ["clear"] => Change::Clear(target),
        _ => return Err("Unknown or incomplete command. Type \"perm help\".".to_owned()),
    })
}

fn group(
    ctx: &mut Ctx,
    sender: &Sender,
    store: &PermStore,
    rank: &str,
    rest: &[&str],
    text: &str,
) -> Answer {
    let book = store.book();
    if book.rank(rank).is_none() {
        return Err(format!(
            "There is no rank {rank}. Type \"perm listgroups\" to see all of them."
        ));
    }
    let name = rank.to_owned();
    let target = Target::Rank(name.clone());
    let asked = match *rest {
        [] | ["info"] => return Ok(rank_info(&book, rank)),
        ["listmembers"] => return Ok(members(&book, rank)),
        ["permission", "check", permission] => {
            let permission = known_permission(ctx, permission)?;
            return Ok(check(&book.rank_holder(rank), &target, &permission));
        }
        ["setname", ..] => Change::Title(name, title(text)?),
        ["setcolor", color] => Change::Color(name, badge_color(ctx, color)?),
        ["setweight", weight] => {
            let weight = weight
                .parse()
                .map_err(|_| "The weight is a number from 0 to 255.".to_owned())?;
            Change::Weight(name, weight)
        }
        ["sethidden", hidden] => Change::Hidden(name, truth(hidden)?),
        _ => shared_change(ctx, target, rest)?,
    };
    change(ctx, sender, store, asked)
}

fn title(text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.chars().count() > MAX_TITLE || text.chars().any(|c| c.is_control() || "<>".contains(c))
    {
        return Err(format!(
            "A name has up to {MAX_TITLE} characters, without < and >. Leave it empty to show none."
        ));
    }
    Ok(text.to_owned())
}

fn badge_color(ctx: &Ctx, name: &str) -> Result<String, String> {
    match ctx.roles.named_color(name) {
        None => Err("There is no such color. Type \"colors\" for a list.".to_owned()),
        Some(color) if color.restricted => Err("This color is only for global badges.".to_owned()),
        Some(color) => Ok(color.name.clone()),
    }
}

fn delete(
    ctx: &mut Ctx,
    sender: &Sender,
    store: &PermStore,
    rank: &str,
    confirm: &[&str],
) -> Answer {
    let members = store.book().members(rank).count();
    if members > 0 && confirm != ["confirm"] {
        return Err(format!(
            "{members} player(s) have rank {rank} and would lose it. To delete it anyway: perm deletegroup {rank} confirm"
        ));
    }
    change(ctx, sender, store, Change::Delete(rank.to_owned()))
}

/// Longer lines do not fit into what a Linux terminal takes at once.
const LINE_FOR_TERMINAL: usize = 4_000;

fn export_line(ctx: &mut Ctx, sender: &Sender, store: &PermStore) -> Answer {
    // It has the ID of every player with a permission, and is too long for the Remote Admin.
    if actor(ctx, sender)? != Actor::Console {
        return Err("Only the server console can export a line.".to_owned());
    }
    let line = store
        .book()
        .to_line()
        .map_err(|e| format!("The line could not be made: {e}."))?;
    let long = if line.len() > LINE_FOR_TERMINAL {
        "\nIt is too long to be pasted into a Linux terminal. There, use perm export <name>."
    } else {
        ""
    };
    Ok(format!(
        "All ranks and players, without the log. On the other server type perm import, this line, and confirm. \
         It has user IDs in it, so do not post it. To change it in the browser: {EDITOR}\n{line}{long}"
    ))
}

fn import_line(
    ctx: &mut Ctx,
    sender: &Sender,
    store: &PermStore,
    line: &str,
    confirm: &[&str],
) -> Answer {
    if actor(ctx, sender)? != Actor::Console {
        return Err("Only the server console can load a line.".to_owned());
    }
    let book = Book::from_line(line)
        .map_err(|e| format!("The line cannot be used: {e}. Nothing was changed."))?;
    let holds = format!(
        "{} rank(s) ({}) and {} player(s)",
        book.ranks.len(),
        book.ranks.keys().cloned().collect::<Vec<_>>().join(", "),
        book.users.len()
    );
    if confirm != ["confirm"] {
        return Err(format!(
            "The line has {holds}. They replace everything that is here now. To do it, type the same again with confirm at the end."
        ));
    }
    match store.import_line(&Actor::Console, book) {
        Ok(saved) => Ok(format!(
            "Loaded {holds}. What was there before is in {}",
            saved.display()
        )),
        Err(e) => Err(format!(
            "The line could not be loaded: {e}. Nothing was changed."
        )),
    }
}

fn import(
    ctx: &mut Ctx,
    sender: &Sender,
    store: &PermStore,
    name: &str,
    confirm: &[&str],
) -> Answer {
    // It replaces every rank at once, past all the rules about weight.
    if actor(ctx, sender)? != Actor::Console {
        return Err("Only the server console can load a backup.".to_owned());
    }
    if confirm != ["confirm"] {
        return Err(format!(
            "This replaces all ranks and permissions. To do it: perm import {name} confirm"
        ));
    }
    match store.import(&Actor::Console, name) {
        Ok(saved) => Ok(format!(
            "Loaded backup {name}. What was there before is in {}",
            saved.display()
        )),
        Err(e) => Err(format!(
            "The backup could not be loaded: {e}. Nothing was changed."
        )),
    }
}

fn check(holder: &Holder, target: &Target, permission: &str) -> String {
    format!(
        "{permission} for {target}: {}",
        describe(holder.verdict(permission).as_ref())
    )
}

fn entries(out: &mut String, entries: &Entries) {
    if entries.is_empty() {
        out.push_str("\nPermissions: none");
        return;
    }
    out.push_str("\nPermissions:");
    for (permission, value) in entries {
        out.push_str(&format!("\n- {permission} = {value}"));
    }
}

fn shown_user(id: &str, user: &User) -> String {
    match user.nickname.as_str() {
        "" => id.to_owned(),
        nickname => format!("{id} ({nickname})"),
    }
}

fn user_info(book: &Book, id: &str, nickname: Option<&str>) -> String {
    let mut user = book.users.get(id).cloned().unwrap_or_default();
    if let Some(nickname) = nickname {
        nickname.clone_into(&mut user.nickname);
    }
    let ranks = book.ranks_of(id);
    let ranks = ranks
        .iter()
        .map(|r| format!("{} (weight {})", r.name, r.weight));
    let mut out = format!(
        "User {}\nRanks: {}",
        shown_user(id, &user),
        ranks.collect::<Vec<_>>().join(", ")
    );
    entries(&mut out, &user.entries);
    out
}

fn rank_info(book: &Book, name: &str) -> String {
    let Some(rank) = book.rank(name) else {
        return format!("There is no rank {name}.");
    };
    let or_none = |text: &str| if text.is_empty() { "none" } else { text }.to_owned();
    let mut out = format!(
        "Rank {}\nName in the game: {}\nColor: {}\nWeight: {}\nHidden: {}\nInherits from: {}\nMembers: {}",
        rank.name,
        or_none(&rank.title),
        if rank.color.is_empty() {
            "default"
        } else {
            &rank.color
        },
        rank.weight,
        rank.hidden,
        or_none(&rank.parents.join(", ")),
        if rank.name == DEFAULT_RANK {
            "everybody without a rank".to_owned()
        } else {
            book.members(&rank.name).count().to_string()
        },
    );
    entries(&mut out, &rank.entries);
    out
}

/// The permissions plugins have told about, and those of the Remote Admin.
fn declared(ctx: &Ctx, part: &str) -> String {
    let ra = ctx.data.permissions.permissions().iter();
    let ra = ra.map(|(name, _)| format!("- {RA_PREFIX}{name}"));
    let editor = MAP_EDITOR_COMMANDS.iter();
    let editor = editor.map(|command| format!("- {}", map_editor_permission(command)));
    let plugins = ctx
        .info
        .declared_permissions
        .map(|list| list())
        .unwrap_or_default();
    let plugins = plugins.iter().map(|known| {
        let about = known.about.replace(['<', '>'], "");
        format!("- {} ({}): {about}", known.name, known.plugin)
    });
    let lines: Vec<String> = plugins
        .chain(ra)
        .chain(editor)
        .filter(|line| line.to_lowercase().contains(part))
        .collect();
    if lines.is_empty() {
        return format!("No known permission contains \"{part}\". Plugins may still use it.");
    }
    format!("Known permissions:\n{}", lines.join("\n"))
}

fn members(book: &Book, rank: &str) -> String {
    if rank == DEFAULT_RANK {
        return format!("Everybody without a rank has {DEFAULT_RANK}.");
    }
    let members: Vec<String> = book
        .members(rank)
        .map(|(id, user)| format!("- {}", shown_user(id, user)))
        .collect();
    if members.is_empty() {
        return format!("Nobody has rank {rank}.");
    }
    format!("Players with rank {rank}:\n{}", members.join("\n"))
}

fn list_ranks(book: &Book) -> String {
    let mut ranks: Vec<_> = book.ranks.values().collect();
    ranks.sort_by_key(|rank| std::cmp::Reverse(rank.weight));
    let lines = ranks.iter().map(|rank| {
        let members = match rank.name.as_str() {
            DEFAULT_RANK => "everybody without a rank".to_owned(),
            name => format!("{} player(s)", book.members(name).count()),
        };
        format!("- {}: weight {}, {members}", rank.name, rank.weight)
    });
    format!("Ranks:\n{}", lines.collect::<Vec<_>>().join("\n"))
}

fn search(book: &Book, permission: &str) -> String {
    let mut lines = Vec::new();
    for name in book.ranks.keys() {
        let verdict = book.rank_holder(name).verdict(permission);
        if verdict.as_ref().is_some_and(|v| v.given) {
            lines.push(format!("- rank {name}: {}", describe(verdict.as_ref())));
        }
    }
    for (id, user) in &book.users {
        let verdict = book.player(id, None).verdict(permission);
        if verdict.as_ref().is_some_and(|v| v.given) {
            lines.push(format!(
                "- {}: {}",
                shown_user(id, user),
                describe(verdict.as_ref())
            ));
        }
    }
    if lines.is_empty() {
        return format!("Nobody has {permission}.");
    }
    format!("Who has {permission}:\n{}", lines.join("\n"))
}

fn log(store: &PermStore, of: &LogOf) -> Answer {
    let lines = store
        .log(of, LOG_SHOWN)
        .map_err(|e| format!("The log could not be read: {e}."))?;
    if lines.is_empty() {
        return Ok("The log is empty.".to_owned());
    }
    let lines = lines.iter().map(|line| {
        let at = DateTime::from_timestamp(line.at, 0).unwrap_or_default();
        let refused = if line.refused { "REFUSED " } else { "" };
        format!(
            "{} UTC {refused}{} {}",
            at.format("%Y-%m-%d %H:%M"),
            line.actor,
            line.text
        )
    });
    Ok(format!(
        "Newest first:\n{}",
        lines.collect::<Vec<_>>().join("\n")
    ))
}
