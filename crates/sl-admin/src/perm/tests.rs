use super::*;

const OWNER: &str = "76561198000000001@steam";
const ADMIN: &str = "76561198000000002@steam";
const GUEST: &str = "76561198000000003@steam";

struct Folder(std::path::PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("sl-perm-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn open(&self) -> PermStore {
        PermStore::open(&self.0.join("permissions.db")).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn rank(name: &str) -> Target {
    Target::Rank(name.into())
}

fn user(id: &str) -> Target {
    Target::User(id.into())
}

fn build(changes: &[Change]) -> Book {
    changes
        .iter()
        .fold(Book::default(), |book, change| book.with(change).unwrap())
}

fn with_rank(name: &str, weight: u8, parents: &[&str], entries: &[(&str, bool)]) -> Vec<Change> {
    let mut changes = vec![
        Change::Create(name.into()),
        Change::Weight(name.into(), weight),
    ];
    changes.extend(
        parents
            .iter()
            .map(|p| Change::AddParent(rank(name), (*p).into())),
    );
    changes.extend(
        entries
            .iter()
            .map(|(p, value)| Change::Set(rank(name), (*p).into(), *value)),
    );
    changes
}

/// owner 100, admin 50 inheriting vip 10, and one member of each of the first two.
fn staff() -> Book {
    let mut changes = with_rank("vip", 10, &[], &[("shop.*", true)]);
    changes.extend(with_rank(
        "admin",
        50,
        &["vip"],
        &[
            ("tools.*", true),
            ("tools.rocket", false),
            ("ra.noclip", true),
        ],
    ));
    changes.extend(with_rank(
        "owner",
        100,
        &[],
        &[(".*", true), ("ra.*", true)],
    ));
    changes.push(Change::AddParent(user(OWNER), "owner".into()));
    changes.push(Change::AddParent(user(ADMIN), "admin".into()));
    build(&changes)
}

fn player(book: &Book, id: &str) -> Actor {
    Actor::Player {
        id: id.into(),
        nickname: "Somebody".into(),
        weight: book.weight_of(id),
        instead: None,
    }
}

fn attempt(book: &Book, id: &str, change: Change) -> Result<Book, Failure> {
    let next = book.with(&change)?;
    book.allows(&player(book, id), &change, &next)?;
    Ok(next)
}

#[track_caller]
fn refuses(book: &Book, id: &str, change: Change) {
    let result = attempt(book, id, change.clone());
    assert!(
        matches!(result, Err(Failure::Refused(_))),
        "{change}: {result:?}"
    );
}

#[test]
fn names_are_checked_and_brought_to_one_spelling() {
    assert_eq!(permission_name(" Shop.Buy ").unwrap(), "shop.buy");
    for all in ["*", ".*", ".^*", ".*.*"] {
        assert_eq!(permission_name(all).unwrap(), ".*", "{all}");
    }
    assert_eq!(permission_name("ra.^*").unwrap(), "ra.*");
    for all in ["ra.map-editor", "ra.Map-Editor.*", "ra.map-editor.^*"] {
        assert_eq!(permission_name(all).unwrap(), "ra.map-editor.*", "{all}");
    }
    for wrong in ["", "-a.b", "a b", "a..b", ".a", "a.*.b", "a*", "<b>.x"] {
        assert!(permission_name(wrong).is_err(), "{wrong}");
    }
    assert_eq!(rank_name("VIP").unwrap(), "vip");
    for wrong in ["", "a b", "-1", "-x", "ł", &"a".repeat(33)] {
        assert!(rank_name(wrong).is_err(), "{wrong}");
    }
    assert_eq!(user_id(OWNER).unwrap(), OWNER);
    assert!(user_id("123456789012345678@discord").is_ok());
    for wrong in [
        "76561198000000001",
        "Nickname",
        "1@steam",
        "76561198000000001@northwood",
    ] {
        assert!(user_id(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn stars_reach_as_many_levels_as_they_say() {
    let book = build(&with_rank(
        "r",
        1,
        &[],
        &[
            ("one.*", true),
            ("two.*.*", true),
            ("all.^*", true),
            ("all.not", false),
        ],
    ));
    let r = book.rank_holder("r");
    for yes in [
        "one.a",
        "two.a",
        "two.a.b",
        "all.a",
        "all.a.b.c.d",
        "all.not.a",
    ] {
        assert!(r.has(yes), "{yes}");
    }
    for no in [
        "one",
        "one.a.b",
        "onea.b",
        "two.a.b.c",
        "all",
        "all.not",
        "other",
    ] {
        assert!(!r.has(no), "{no}");
    }
    assert!(r.has_all("one.*") && !r.has_all("one.^*") && !r.has_all("all.^*"));
}

#[test]
fn everything_does_not_include_the_remote_admin() {
    let book = build(&with_rank("r", 1, &[], &[(".*", true)]));
    let r = book.rank_holder("r");
    assert!(r.has("a.b.c") && r.has(".*"));
    assert!(!r.has("ra.noclip") && !r.has("ra.*") && !r.has_all("ra.*"));
}

#[test]
fn the_nearest_and_most_exact_entry_decides() {
    let book = staff();
    let admin = book.player(ADMIN, None);
    assert!(admin.has("tools.heal") && !admin.has("tools.rocket") && admin.has("shop.buy"));
    let verdict = admin.verdict("shop.buy").unwrap();
    assert_eq!(
        (verdict.entry.as_str(), verdict.rank.as_deref()),
        ("shop.*", Some("vip"))
    );

    // The player's own entry wins, and so does the heavier of two ranks.
    let book = book
        .with(&Change::Set(user(ADMIN), "tools.rocket".into(), true))
        .unwrap();
    assert!(book.player(ADMIN, None).has("tools.rocket"));
    let mut changes = with_rank("low", 1, &[], &[("x.a", true), ("x.b", false)]);
    changes.extend(with_rank("high", 2, &[], &[("x.a", false), ("x.b", true)]));
    changes.extend(with_rank("same", 2, &[], &[("x.b", false)]));
    changes.push(Change::AddParent(user(GUEST), "low".into()));
    changes.push(Change::AddParent(user(GUEST), "high".into()));
    let book = build(&changes);
    let guest = book.player(GUEST, None);
    assert!(!guest.has("x.a") && guest.has("x.b"));
    let book = book
        .with(&Change::AddParent(user(GUEST), "same".into()))
        .unwrap();
    assert!(
        !book.player(GUEST, None).has("x.b"),
        "a refusal wins between equals"
    );
}

#[test]
fn everybody_without_a_rank_has_default() {
    let book = staff()
        .with(&Change::Set(rank("default"), "chat.use".into(), true))
        .unwrap();
    assert!(book.player(GUEST, None).has("chat.use"));
    assert!(book.player(OWNER, None).has("ra.noclip"));
    assert!(
        !book.player(ADMIN, None).has("chat.use"),
        "admin does not inherit it"
    );
    // A rank set until the player leaves counts in place of theirs.
    assert!(!book.player(OWNER, Some("vip")).has("tools.heal"));
    assert!(book.player(OWNER, Some("default")).has("chat.use"));
}

#[test]
fn inheriting_in_a_circle_ends() {
    let mut changes = with_rank("a", 1, &[], &[]);
    changes.extend(with_rank("b", 1, &["a"], &[("x.y", true)]));
    changes.push(Change::AddParent(rank("a"), "b".into()));
    assert!(build(&changes).rank_holder("a").has("x.y"));
}

#[test]
fn nobody_reaches_up_to_their_own_weight() {
    let book = staff();
    refuses(&book, ADMIN, Change::AddParent(user(ADMIN), "vip".into()));
    refuses(&book, ADMIN, Change::AddParent(user(GUEST), "admin".into()));
    refuses(
        &book,
        ADMIN,
        Change::SetParent(GUEST.into(), "owner".into()),
    );
    refuses(&book, ADMIN, Change::Clear(user(OWNER)));
    refuses(
        &book,
        ADMIN,
        Change::Set(rank("admin"), "tools.x".into(), true),
    );
    refuses(&book, ADMIN, Change::Delete("owner".into()));
    refuses(&book, ADMIN, Change::Weight("vip".into(), 50));
    refuses(&book, GUEST, Change::Create("mine".into()));
    refuses(&book, OWNER, Change::Set(user(OWNER), "x.y".into(), true));
    assert!(attempt(&book, ADMIN, Change::AddParent(user(GUEST), "vip".into())).is_ok());
    assert!(attempt(&book, ADMIN, Change::Weight("vip".into(), 49)).is_ok());
    assert!(attempt(&book, OWNER, Change::Clear(user(ADMIN))).is_ok());
}

#[test]
fn nobody_gives_what_they_do_not_have() {
    let book = staff();
    refuses(
        &book,
        ADMIN,
        Change::Set(user(GUEST), "secret.door".into(), true),
    );
    refuses(
        &book,
        ADMIN,
        Change::Set(user(GUEST), "tools.rocket".into(), true),
    );
    refuses(&book, ADMIN, Change::Set(user(GUEST), "ra.*".into(), true));
    // tools.rocket is refused to them, so they do not have all of it.
    refuses(
        &book,
        ADMIN,
        Change::Set(user(GUEST), "tools.*".into(), true),
    );
    assert!(
        attempt(
            &book,
            ADMIN,
            Change::Set(user(GUEST), "tools.heal".into(), true)
        )
        .is_ok()
    );
    assert!(
        attempt(
            &book,
            ADMIN,
            Change::Set(user(GUEST), "ra.noclip".into(), true)
        )
        .is_ok()
    );

    // Not by way of a lighter rank that has more, nor by removing a refusal.
    let mut changes = with_rank("odd", 5, &[], &[("secret.door", true)]);
    changes.extend(with_rank(
        "held",
        5,
        &[],
        &[("tools.*", true), ("tools.rocket", false)],
    ));
    let book = changes.iter().fold(book, |book, c| book.with(c).unwrap());
    refuses(&book, ADMIN, Change::AddParent(user(GUEST), "odd".into()));
    refuses(&book, ADMIN, Change::AddParent(rank("vip"), "odd".into()));
    refuses(
        &book,
        ADMIN,
        Change::Unset(rank("held"), "tools.rocket".into()),
    );
}

#[test]
fn a_lighter_rank_cannot_be_used_against_a_heavier_one() {
    // admin inherits vip, so somebody between them could take from admin through vip.
    let mut changes = with_rank("mod", 20, &[], &[("shop.*", true)]);
    changes.push(Change::AddParent(user(GUEST), "mod".into()));
    let book = changes
        .iter()
        .fold(staff(), |book, c| book.with(c).unwrap());
    refuses(
        &book,
        GUEST,
        Change::Set(rank("vip"), "shop.*".into(), false),
    );
    refuses(&book, GUEST, Change::Delete("vip".into()));
    assert!(
        attempt(
            &book,
            GUEST,
            Change::Set(rank("vip"), "shop.x".into(), true)
        )
        .is_ok()
    );
}

#[test]
fn the_console_and_plugins_are_not_limited() {
    let book = Book::default();
    for actor in [Actor::Console, Actor::Plugin("Shop".into())] {
        let change = Change::Create("owner".into());
        let next = book.with(&change).unwrap();
        assert!(book.allows(&actor, &change, &next).is_ok());
    }
}

#[test]
fn changes_that_make_no_sense() {
    let book = staff();
    for change in [
        Change::Create("vip".into()),
        Change::Delete("default".into()),
        Change::Delete("none".into()),
        Change::Weight("default".into(), 5),
        Change::AddParent(user(GUEST), "none".into()),
        Change::AddParent(rank("vip"), "vip".into()),
        Change::RemoveParent(user(GUEST), "vip".into()),
        Change::Unset(rank("vip"), "x.y".into()),
        Change::Clear(user(GUEST)),
    ] {
        assert!(
            matches!(book.with(&change), Err(Failure::Invalid(_))),
            "{change}"
        );
    }
    let without = book.with(&Change::Delete("admin".into())).unwrap();
    assert!(
        !without.users.contains_key(ADMIN),
        "nothing is left of them"
    );
}

#[test]
fn changes_are_kept_and_logged() {
    let folder = Folder::new("kept");
    let store = folder.open();
    assert!(store.book().is_fresh());
    let console = Actor::Console;
    let go = |change: Change| store.change(&console, &change, Some("Nick")).unwrap();
    assert!(go(Change::Create("vip".into())));
    assert!(go(Change::Title("vip".into(), "VIP \"1\"".into())));
    assert!(go(Change::Weight("vip".into(), 7)));
    assert!(go(Change::Set(rank("vip"), "shop.*".into(), true)));
    assert!(go(Change::Set(user(GUEST), "shop.sell".into(), false)));
    assert!(go(Change::AddParent(user(GUEST), "vip".into())));
    assert!(
        !go(Change::AddParent(user(GUEST), "vip".into())),
        "nothing to change"
    );
    let revision = store.revision();
    let guest = player(&store.book(), GUEST);
    let refused = store.change(&guest, &Change::Delete("vip".into()), None);
    assert!(matches!(refused, Err(Failure::Refused(_))));
    assert_eq!(store.revision(), revision);

    let again = folder.open();
    assert_eq!(again.book(), store.book());
    assert_eq!(again.book().users[GUEST].nickname, "Nick");
    let log = again.log(&LogOf::Everything, 3).unwrap();
    assert!(log[0].refused && log[0].text.contains("vip") && !log[1].refused);
    assert_eq!(log.len(), 3);
    assert_eq!(again.log(&LogOf::Only(user(GUEST)), 50).unwrap().len(), 2);
}

#[test]
fn servers_of_other_ports_see_changes_and_do_not_undo_them() {
    let folder = Folder::new("ports");
    let (one, two) = (folder.open(), folder.open());
    one.change(&Actor::Console, &Change::Create("a".into()), None)
        .unwrap();
    // The second one has not looked yet, and keeps the rank all the same.
    two.change(&Actor::Console, &Change::Create("b".into()), None)
        .unwrap();
    assert!(two.book().ranks.contains_key("a"));
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let before = one.revision();
    one.poll().unwrap();
    assert!(one.book().ranks.contains_key("b") && one.revision() > before);
    let now = one.revision();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    one.poll().unwrap();
    assert_eq!(one.revision(), now);
}

#[test]
fn a_backup_comes_back_and_saves_what_was_there() {
    let folder = Folder::new("backup");
    let store = folder.open();
    store
        .change(&Actor::Console, &Change::Create("old".into()), None)
        .unwrap();
    assert!(store.export("one").unwrap().exists());
    assert!(
        store.export("one").is_err(),
        "a backup is never written over"
    );
    store
        .change(&Actor::Console, &Change::Delete("old".into()), None)
        .unwrap();
    store
        .change(&Actor::Console, &Change::Create("new".into()), None)
        .unwrap();
    let saved = store.import(&Actor::Console, "one").unwrap();
    assert!(store.book().rank("old").is_some() && store.book().rank("new").is_none());
    let saved = saved.file_stem().unwrap().to_str().unwrap().to_owned();
    store.import(&Actor::Console, &saved).unwrap();
    assert!(store.book().rank("new").is_some());

    for wrong in ["", "../x", "a/b", "none"] {
        assert!(store.import(&Actor::Console, wrong).is_err(), "{wrong}");
    }
    let foreign = folder.0.join("permissions-backup/foreign.db");
    std::fs::write(&foreign, b"not a database at all, only text").unwrap();
    assert!(store.import(&Actor::Console, "foreign").is_err());
    assert!(store.book().rank("new").is_some());
}

#[test]
fn everything_but_the_log_fits_in_one_line() {
    let folder = Folder::new("line");
    let store = folder.open();
    let admin = "76561198000000001@steam";
    let user = || Target::User(admin.into());
    let rank = || Target::Rank("admin".into());
    for change in [
        Change::Create("admin".into()),
        Change::Create("vip".into()),
        Change::Title("admin".into(), "Administrator ąż".into()),
        Change::Color("admin".into(), "red".into()),
        Change::Weight("admin".into(), 80),
        Change::Hidden("admin".into(), true),
        Change::Set(rank(), "ra.*".into(), true),
        Change::Set(rank(), "shop.free".into(), false),
        Change::AddParent(rank(), "vip".into()),
        Change::AddParent(user(), "admin".into()),
        Change::Set(user(), "shop.*".into(), true),
    ] {
        store
            .change(&Actor::Console, &change, Some("Somebody"))
            .unwrap();
    }
    let line = store.book().to_line().unwrap();
    assert!(is_line(&line) && !is_line("permissions"));
    assert!(line.bytes().all(|b| b.is_ascii_graphic()), "{line}");

    let other = Folder::new("line-other");
    let other = other.open();
    other
        .change(&Actor::Console, &Change::Create("old".into()), None)
        .unwrap();
    let saved = other
        .import_line(&Actor::Console, Book::from_line(&line).unwrap())
        .unwrap();
    assert_eq!(other.book(), store.book());
    other.reload().unwrap();
    assert_eq!(other.book(), store.book(), "it is in the database too");
    assert!(saved.exists());
    let log = other.log(&LogOf::Everything, 100).unwrap();
    assert_eq!(log.len(), 2, "the log of the first server stays there");
    assert_eq!(log[0].text, "imported a line");
}

#[test]
fn a_wrong_line_is_refused() {
    let book = Book::default()
        .with(&Change::Create("admin".into()))
        .unwrap();
    let line = book.to_line().unwrap();
    for end in 0..line.len() {
        assert!(Book::from_line(&line[..end]).is_err(), "cut off at {end}");
    }
    let mut other = line.clone().into_bytes();
    let at = line.len() / 2;
    other[at] = if other[at] == b'A' { b'B' } else { b'A' };
    assert!(Book::from_line(std::str::from_utf8(&other).unwrap()).is_err());
    assert!(Book::from_line(&line.replacen("perm1:", "perm2:", 1)).is_err());

    let refused = |change: &dyn Fn(&mut Book)| {
        let mut book = book.clone();
        change(&mut book);
        assert!(Book::from_line(&book.to_line().unwrap()).is_err());
    };
    refused(&|book| drop(book.ranks.remove(DEFAULT_RANK)));
    refused(&|book| book.ranks.get_mut(DEFAULT_RANK).unwrap().weight = 5);
    refused(&|book| book.ranks.get_mut("admin").unwrap().parents = vec!["none".into()]);
    refused(&|book| book.ranks.get_mut("admin").unwrap().title = "<b>".into());
    refused(&|book| {
        let entries = &mut book.ranks.get_mut("admin").unwrap().entries;
        entries.insert("RA.*".into(), true);
    });
    refused(&|book| drop(book.users.insert("a nickname".into(), User::default())));
}

#[test]
fn a_foreign_file_is_left_alone() {
    let folder = Folder::new("foreign");
    let path = folder.0.join("permissions.db");
    std::fs::write(&path, b"somebody else's file, long enough to be looked at").unwrap();
    assert!(PermStore::open(&path).is_err());
    assert!(std::fs::read(&path).unwrap().starts_with(b"somebody"));
}

#[test]
fn questions_of_plugins_are_shown_once() {
    let folder = Folder::new("verbose");
    let store = folder.open();
    let ask = || store.ask("Nick", "shop.buy", |book| book.player(GUEST, None));
    assert!(!ask());
    assert!(store.take_questions().is_empty());
    store.set_verbose(true);
    ask();
    ask();
    assert_eq!(
        store.take_questions(),
        ["Nick asked for shop.buy: no, nothing gives it"]
    );
}

#[test]
fn the_map_editor_is_part_of_the_remote_admin() {
    let mut changes = with_rank("owner", 100, &[], &[("ra.*", true)]);
    changes.extend(with_rank("plugins", 90, &[], &[(".*", true)]));
    changes.extend(with_rank(
        "builder",
        10,
        &[],
        &[("ra.map-editor.*", true), ("ra.map-editor.delete", false)],
    ));
    changes.extend(with_rank("loader", 5, &[], &[("ra.map-editor.load", true)]));
    changes.extend(with_rank(
        "admin",
        50,
        &[],
        &[("ra.facilitymanagement", true)],
    ));
    let book = build(&changes);
    let has =
        |rank: &str, command: &str| book.rank_holder(rank).has(&map_editor_permission(command));
    assert!(has("owner", "create") && has("owner", "delete"));
    assert!(has("builder", "create") && !has("builder", "delete"));
    assert!(has("loader", "load") && !has("loader", "create"));
    assert!(!has("admin", "list") && !has("plugins", "list"));
    let any = |rank: &str| book.rank_holder(rank).has_map_editor();
    assert!(any("owner") && any("builder") && any("loader"));
    assert!(!any("admin") && !any("plugins") && !any("default"));
}
