use super::*;

#[test]
#[ignore = "requires exact private Greenfield Services Host, SDK, fixture package and strict pinned offline game data"]
fn greenfield_scoped_game_reads_real_owner_work() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    let (mut game, pickup_net_id) =
        Harness::with_managed_backend(false, sl_config::slforge::ManagedBackend::Greenfield);
    assert!(game.runtime.greenfield.is_some() && game.runtime.host.is_none());
    let joined = game.connect();
    let host = game.players.get(0).expect("real host");
    let world = game.session.world_id();
    let rooms = game.session.room_count();
    let doors = game.doors.ra_doors(&game.world);
    let pickup = game
        .session
        .pickup_views(&game.world)
        .into_iter()
        .find(|row| row.net_id == pickup_net_id)
        .expect("real fixture pickup");
    let marker = game.root.join("data/witness.local.scoped-reads/scope.txt");
    assert!(
        !marker.exists() && game.runtime.has_pending_work(),
        "work consumed before the owner scope"
    );
    for _ in 0..32 {
        if !game.runtime.has_pending_work() {
            break;
        }
        game.runtime.drain_owner_work_in_command_phase(
            &mut game.session,
            &mut game.world,
            &mut game.doors,
            &mut game.server,
            &game.players,
            game.now,
        );
    }
    assert!(
        !game.runtime.has_pending_work(),
        "owner queue did not converge"
    );
    let raw = game.read("witness.local.scoped-reads/scope.txt");
    let fields = raw.trim_end().split(',').collect::<Vec<_>>();
    assert_eq!(
        fields.len(),
        14,
        "fixture wrote an unexpected witness shape"
    );
    let n = |index: usize| fields[index].parse::<u64>().unwrap();
    let signed = |index: usize| fields[index].parse::<i32>().unwrap();
    assert!(n(0) != 0 && n(3) != 0 && n(9) != 0 && n(12) != 0);
    assert_eq!(
        (n(1), signed(2), n(4), signed(5)),
        (
            u64::from(host.net_id),
            host.player_id,
            u64::from(joined.net_id),
            joined.player_id,
        )
    );
    assert_eq!((n(6), n(7)), (world, rooms as u64));
    assert!(
        doors
            .iter()
            .any(|d| (u64::from(d.net_id), d.component as u64) == (n(8), n(10)))
    );
    assert_eq!(
        (n(11), n(13)),
        (u64::from(pickup_net_id), u64::from(pickup.serial))
    );
    let costs = game.runtime.take_cost_snapshot();
    let owner = costs
        .iter()
        .filter(|row| row.operation == "owner_work")
        .collect::<Vec<_>>();
    assert_eq!(owner.len(), 1);
    assert_eq!(
        (
            owner[0].plugin_id.as_str(),
            owner[0].calls,
            owner[0].rejections,
            owner[0].dropped_records
        ),
        ("witness.local.scoped-reads", 1, 0, 0)
    );
    game.runtime.shutdown_with_bus(game.server.plugin_events());
    assert!(game.runtime.shutdown && game.runtime.greenfield.is_none());
    println!(
        "GREENFIELD_SCOPED_GAME_READS host={} player={} world={world} rooms={rooms} pickup={pickup_net_id} owner_work=1",
        host.net_id, joined.net_id
    );
}
