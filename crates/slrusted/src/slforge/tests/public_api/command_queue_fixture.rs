//! Actual Named CLR + native command admission + published owner drain; no sockets.
use super::*;

const FIRST: &str = "witness.z.queue-first";
const SECOND: &str = "witness.a.queue-second";
const ALIAS: &str = "queue-phase-alias";

fn owner_counts(f: &Harness) -> Vec<(String, u64)> {
    f.runtime
        .take_cost_snapshot()
        .into_iter()
        .filter(|row| row.operation == "owner_work")
        .map(|row| {
            assert_eq!((row.rejections, row.dropped_records), (0, 0));
            (row.plugin_id, row.calls)
        })
        .collect()
}

#[test]
#[ignore = "requires pinned Named, v9 command witness packages and extracted game assets"]
fn installed_named_queued_command_admission_and_retirement() {
    let (mut f, _) = Harness::with_map();
    let joined = f.connect();
    assert!(joined.player_incarnation > 0);
    let path = PathBuf::from(
        std::env::var_os("SLFORGE_COMMAND_PHASE_LOG").expect("absolute evidence log path"),
    );
    assert!(path.is_absolute() && !path.exists());
    let host = Arc::clone(f.runtime.host.as_ref().expect("Named backend"));
    // Load in the reverse order of lexical plugin IDs so first-by-ID cannot pass.
    for leaf in ["first", "second"] {
        let directory = f.root.join("manual").join(leaf);
        host.command(1, directory.to_str().unwrap()).unwrap();
    }
    let raw = || std::fs::read_to_string(&path).unwrap();
    assert_eq!(raw(), "first:enabled\nsecond:enabled\n");
    assert!(!f.runtime.has_pending_work());

    let builtin = f.command(Sender::Console, "tps");
    assert!(!builtin.is_empty() && !builtin.contains("witness-builtin-shadow"));
    assert_eq!(raw(), "first:enabled\nsecond:enabled\n");
    let denied = f.command(Sender::Player(PLAYER), &format!("{ALIAS} denied"));
    assert!(denied.contains("do not have permission"), "{denied}");
    assert!(
        !f.runtime.has_pending_work(),
        "denial fell through to later public claimant"
    );

    let admitted = f.command_with_permissions(
        Sender::Player(PLAYER),
        &format!("{ALIAS} granted 17"),
        sl_admin::permissions::perm::GIVING_ITEMS,
    );
    assert_eq!(admitted, "Queued.");
    assert!(f.runtime.has_pending_work());
    assert_eq!(raw(), "first:enabled\nsecond:enabled\n", "ran inline");
    f.drain();
    let first_work = format!(
        "first:RemoteAdmin:1:{}:True:{ALIAS}:granted,17\n",
        joined.player_incarnation
    );
    let accepted = format!("first:enabled\nsecond:enabled\n{first_work}");
    assert_eq!(raw(), accepted);
    assert_eq!(owner_counts(&f), [(FIRST.to_owned(), 1)]);
    f.drain();
    assert_eq!(raw(), accepted, "duplicate work on second drain");

    assert_eq!(
        f.command_with_permissions(
            Sender::Player(PLAYER),
            &format!("{ALIAS} discard"),
            sl_admin::permissions::perm::GIVING_ITEMS,
        ),
        "Queued."
    );
    assert!(f.runtime.has_pending_work());
    host.command(2, FIRST).unwrap();
    assert!(
        !f.runtime.has_pending_work(),
        "retirement retained pending command"
    );
    f.drain();
    let retired = format!("{accepted}first:disabled\n");
    assert_eq!(raw(), retired);
    assert!(owner_counts(&f).is_empty());

    assert_eq!(
        f.command(Sender::Player(PLAYER), &format!("{ALIAS} fallback")),
        "Queued."
    );
    assert_eq!(raw(), retired);
    f.drain();
    let second_work = format!(
        "second:RemoteAdmin:1:{}:True:{ALIAS}:fallback\n",
        joined.player_incarnation
    );
    assert_eq!(owner_counts(&f), [(SECOND.to_owned(), 1)]);
    host.command(2, SECOND).unwrap();
    assert_eq!(raw(), format!("{retired}{second_work}second:disabled\n"));
    assert_eq!(
        f.command(Sender::Player(PLAYER), &format!("{ALIAS} removed")),
        "Unknown command!"
    );
    assert!(!f.runtime.has_pending_work());
    f.runtime.shutdown();
    println!(
        "PASS NAMED_COMMAND_PHASE builtin=1 denied=1 granted=1 retired_pending=1 fallback=1 late=0"
    );
}
