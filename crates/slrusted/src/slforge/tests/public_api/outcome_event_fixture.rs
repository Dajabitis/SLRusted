//! Typed outcome signals through the genuine in-memory CoreCLR bridge, never sockets.
use super::*;
use sl_plugin_api::{ResurrectionPlayer, Scp049ResurrectionCompleted};

fn identity(f: &Harness, conn: ConnectionId) -> ResurrectionPlayer {
    let player = f.players.get(conn).expect("current fixture player");
    let incarnation = f.session.plugin_player_incarnation(conn);
    assert_ne!(incarnation, 0);
    ResurrectionPlayer {
        connection_id: conn,
        net_id: player.net_id,
        player_id: player.player_id,
        incarnation,
    }
}

fn identity_row(p: ResurrectionPlayer) -> String {
    format!(
        "{}\t{}\t{}\t{}",
        p.connection_id, p.net_id, p.player_id, p.incarnation
    )
}

#[test]
#[ignore = "run slforge/tests/run-scene.ps1 -Scp049OutcomeProbe with the local .NET 8 nethost"]
fn scp049_outcome_event_reaches_coreclr_and_retires() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut f, _) = Harness::with_map();
    assert!(f.runtime.host.as_ref().is_some_and(|host| host.is_active()));
    const REPORT: &str = "scp049-outcome-probe/resurrection.tsv";
    let log = f.root.join("data").join(REPORT);
    assert!(!log.exists(), "use an empty local evidence directory");
    for (conn, role) in [(1, role::SCP_049), (2, role::SCP_049_2)] {
        f.connect_at(conn);
        f.session.set_role(
            conn,
            role,
            &f.players,
            &mut f.world,
            &mut f.server,
            f.now,
            &mut rand::thread_rng(),
        );
        assert_eq!(f.session.role(conn).unwrap().role, role);
    }
    f.drain();
    assert!(!log.exists(), "normal role assignment is not an outcome");

    // Exercise the real bus attachment and ABI callback independently of the
    // ability producer, which is covered by the sl-game SCP-049 fixture.
    let mut event = Scp049ResurrectionCompleted {
        doctor: identity(&f, 1),
        revived: identity(&f, 2),
    };
    let row = format!(
        "scp049\t{}\t{}\n",
        identity_row(event.doctor),
        identity_row(event.revived)
    );
    f.server.plugin_events().dispatch(&mut event);
    assert!(
        f.runtime.has_pending_work(),
        "the real plugin queued its receipt"
    );
    assert!(!log.exists(), "no owner-command work during bus dispatch");
    f.drain();
    assert_eq!(f.read(REPORT), row);

    // Replacing a generation must discard its already-posted owner work.
    f.server.plugin_events().dispatch(&mut event);
    assert!(f.runtime.has_pending_work());
    f.host("slforge reload scp049-outcome-probe");
    f.drain();
    assert_eq!(
        f.read(REPORT),
        row,
        "retired generation ran a queued report"
    );

    f.server.plugin_events().dispatch(&mut event);
    assert!(f.runtime.has_pending_work(), "new generation is subscribed");
    f.drain();
    assert_eq!(f.read(REPORT), row.repeat(2));

    f.host("slforge unload scp049-outcome-probe");
    f.server.plugin_events().dispatch(&mut event);
    assert!(
        !f.runtime.has_pending_work(),
        "retired subscriber received an outcome"
    );
    f.drain();
    assert_eq!(f.read(REPORT), row.repeat(2));
    f.runtime.shutdown_with_bus(f.server.plugin_events());
    assert!(f.runtime.shutdown);
    println!("SLFORGE_SCP049_REAL_OUTCOME_VERIFIED=1");
}
