use std::path::PathBuf;

pub fn root() -> PathBuf {
    std::env::var_os("SLRUSTED_TEST_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"))
}

#[allow(dead_code)]
pub fn missing(reason: &str) {
    assert_ne!(
        std::env::var("SLRUSTED_STRICT_FIXTURES").as_deref(),
        Ok("1"),
        "{reason} under {}",
        root().display()
    );
    eprintln!("skipped: {reason}");
}

use sl_game::{players::Players, session::Session};
use sl_net::{MirrorServer, world::World};

#[allow(dead_code)]
pub fn reconnect(
    session: &mut Session,
    players: &mut Players,
    world: &mut World,
    server: &mut MirrorServer,
    now: f64,
) {
    let net_id = players.get(1).unwrap().net_id;
    session.on_disconnected(1, Some(net_id));
    players.on_disconnected(world, server, 1, now);
    server.on_disconnected(1);
    server.on_connected(1, now);
    players
        .on_add_player(world, server, 1, now)
        .unwrap()
        .unwrap();
    session.on_player_added(1);
    session.on_ready_client(1, players, world, server, now);
}

#[allow(dead_code)]
pub fn restart(previous: &mut Session, next: &mut Session) {
    assert!(previous.note_round_restart_requested());
    next.carry_role_history(previous);
    next.carry_resource_lifecycle(previous);
    assert!(next.note_round_restarted());
}
