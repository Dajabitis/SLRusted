//! Installed Greenfield CLR + native command admission + published owner drain; no sockets.
use super::*;

const FIRST: &str = "witness.z.queue-first";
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

#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
fn pump_greenfield_commands(f: &mut Harness) {
    for _ in 0..32 {
        f.runtime.drain_owner_work_in_command_phase(
            &mut f.session,
            &mut f.world,
            &mut f.doors,
            &mut f.server,
            &f.players,
            f.now,
        );
        if !f.runtime.has_pending_work() {
            return;
        }
    }
    panic!("Greenfield command work did not converge");
}

#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
#[test]
#[ignore = "requires exact Services64/Commands Greenfield host and the first CommandPhaseWitness package"]
fn installed_greenfield_queued_command_sender_and_retirement() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_GREENFIELD_COMMANDS").as_deref(),
        Ok("1")
    );
    assert_eq!(
        std::env::var("SLFORGE_COMMAND_PHASE_SCOPED").as_deref(),
        Ok("1")
    );
    let (mut f, _) =
        Harness::with_map_options(false);
    assert!(f.runtime.greenfield.is_some());
    let first = f.connect();
    assert_ne!(first.player_incarnation, 0);
    let path = PathBuf::from(std::env::var_os("SLFORGE_COMMAND_PHASE_LOG").unwrap());
    assert!(path.is_absolute());
    let rows = || std::fs::read_to_string(&path).unwrap();
    let enabled = "first:enabled\n";
    assert_eq!(
        rows(),
        enabled,
        "expected exactly one preinstalled C# fixture"
    );
    assert!(!f.runtime.has_pending_work());

    let builtin = f.command(Sender::Console, "tps");
    assert!(!builtin.is_empty() && !builtin.contains("witness-builtin-shadow"));
    assert_eq!(
        f.command(Sender::Player(PLAYER), "queue-phase-unknown"),
        "Unknown command!"
    );
    let denied = f.command(Sender::Player(PLAYER), &format!("{ALIAS} denied"));
    assert!(denied.contains("do not have permission"), "{denied}");
    assert!(!f.runtime.has_pending_work());
    assert_eq!(rows(), enabled);

    let admit = |f: &mut Harness, name: &str| {
        assert_eq!(
            f.command_with_permissions(
                Sender::Player(PLAYER),
                &format!("{ALIAS} {name}"),
                sl_admin::permissions::perm::GIVING_ITEMS
            ),
            "Queued."
        );
        assert!(f.runtime.has_pending_work());
    };
    admit(&mut f, "current");
    assert_eq!(rows(), enabled, "Greenfield command ran inline");
    pump_greenfield_commands(&mut f);
    let current = format!(
        "{enabled}first:RemoteAdmin:1:{}:True:{ALIAS}:current\n",
        first.player_incarnation
    );
    assert_eq!(rows(), current);
    assert_eq!(owner_counts(&f), [(FIRST.to_owned(), 1)]);
    pump_greenfield_commands(&mut f);
    assert_eq!(rows(), current);
    assert!(owner_counts(&f).is_empty());

    admit(&mut f, "previous");
    f.session.on_disconnected(PLAYER, Some(first.net_id));
    f.players
        .on_disconnected(&mut f.world, &mut f.server, PLAYER, f.now);
    f.server.on_disconnected(PLAYER);
    f.runtime.note_player_removed(PLAYER);
    let second = f.connect();
    assert_ne!(first.player_incarnation, second.player_incarnation);
    admit(&mut f, "replacement");
    assert_eq!(rows(), current, "a queued reconnect witness ran inline");
    pump_greenfield_commands(&mut f);
    let both = format!(
        "{current}first:RemoteAdmin:1:{}:False:{ALIAS}:previous\nfirst:RemoteAdmin:1:{}:True:{ALIAS}:replacement\n",
        first.player_incarnation, second.player_incarnation
    );
    assert_eq!(rows(), both);
    assert_eq!(owner_counts(&f), [(FIRST.to_owned(), 2)]);

    admit(&mut f, "discard");
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(!f.runtime.has_pending_work());
    assert_eq!(rows(), format!("{both}first:disabled\n"));
    assert_eq!(
        f.command(Sender::Player(PLAYER), &format!("{ALIAS} stopped")),
        "Unknown command!"
    );
    assert_eq!(rows(), format!("{both}first:disabled\n"));
    println!("PASS GREENFIELD_COMMANDS joined=1 denied=1 stale=1 replacement=1 post_stop=0");
}

#[cfg(all(
    feature = "greenfield-game-interop",
    target_arch = "x86_64",
    target_endian = "little"
))]
#[test]
#[ignore = "requires pinned Greenfield host and the first CommandPhaseWitness package; set private Commands flag off"]
fn installed_greenfield_commands_flag_off() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    assert_ne!(
        std::env::var("SLFORGE_PRIVATE_GREENFIELD_COMMANDS").as_deref(),
        Ok("1")
    );
    let (mut f, _) =
        Harness::with_map_options(false);
    assert!(f.runtime.greenfield.is_some());
    f.connect();
    let path = PathBuf::from(std::env::var_os("SLFORGE_COMMAND_PHASE_LOG").unwrap());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "first:enabled\n");
    assert_eq!(
        f.command_with_permissions(
            Sender::Player(PLAYER),
            &format!("{ALIAS} off"),
            sl_admin::permissions::perm::GIVING_ITEMS
        ),
        "Unknown command!"
    );
    assert!(!f.runtime.has_pending_work());
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "first:enabled\nfirst:disabled\n"
    );
    println!("PASS GREENFIELD_COMMANDS_FLAG_OFF loaded=1 delivered=0");
}
