//! `Player.UserId` read by an installed plugin; no sockets.
use super::*;

#[test]
#[ignore = "requires the current managed host and the built UserIdWitness as the only fixture package"]
fn installed_user_id_is_the_authenticated_account() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_GREENFIELD_COMMANDS").as_deref(),
        Ok("1")
    );
    let (mut f, _) = Harness::with_map_options(false);
    f.connect();
    let read = |f: &mut Harness| {
        assert_eq!(f.command(Sender::Console, "user-id-witness"), "Queued.");
        f.drain();
        f.read("UserIdWitness/user-id.txt")
    };
    assert_eq!(read(&mut f), "none", "not authenticated");
    for account in ["76561198000000000@steam", "76561198000000001@steam"] {
        f.session
            .set_player_identity(PLAYER, Some(account.to_owned()), String::new());
        assert_eq!(read(&mut f), account);
    }
    f.runtime.shutdown_with_bus(f.server.plugin_events());
}
