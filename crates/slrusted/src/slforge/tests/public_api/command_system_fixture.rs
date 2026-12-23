//! `CommandSystem.ICommand` classes through native command routing and an installed plugin; no sockets.
use super::*;

#[test]
#[ignore = "requires the current managed host and the built CommandSystemWitness as the only fixture package"]
fn installed_command_classes_use_the_live_game_and_reply_at_once() {
    let _guard = TEST_RUNTIME_LOCK.lock().unwrap();
    assert_eq!(
        std::env::var("SLFORGE_PRIVATE_GREENFIELD_COMMANDS").as_deref(),
        Ok("1")
    );
    let (mut f, _) = Harness::with_map_options(false);
    f.connect();
    f.session.set_nickname(PLAYER, "Witness".to_owned());
    let mut list = sl_plugin_api::CommandListRequested::default();
    f.server.plugin_events().dispatch(&mut list);
    let info = |name: &str, aliases: &[&str], description: &str, usage: Option<Vec<String>>| {
        sl_plugin_api::PluginCommandInfo {
            name: name.to_owned(),
            aliases: aliases.iter().map(|&alias| alias.to_owned()).collect(),
            description: description.to_owned(),
            usage,
        }
    };
    let player = Some(vec!["%player%".to_owned()]);
    list.commands.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(
        list.commands,
        [
            info("account", &["acc"], "Shows a player's user ID", player),
            info("wound", &[], "Sets the sender's health", None),
        ],
        "client console commands are not suggested"
    );
    let manage = sl_admin::permissions::perm::PLAYERS_MANAGEMENT;

    assert_eq!(f.command(Sender::Console, "account Witness"), "none");
    for account in ["76561198000000000@steam", "76561198000000001@steam"] {
        f.session
            .set_player_identity(PLAYER, Some(account.to_owned()), String::new());
        assert_eq!(f.command(Sender::Console, "account Witness"), account);
    }

    assert_eq!(
        f.command(Sender::Player(PLAYER), "wound 40"),
        "You don't have permission to use this command! (PlayersManagement)"
    );
    f.session.set_role(
        PLAYER,
        role::SCIENTIST,
        &f.players,
        &mut f.world,
        &mut f.server,
        f.now,
        &mut rand::thread_rng(),
    );
    let before = f.health();
    assert_ne!(before, 40.0);
    assert_eq!(
        f.command_with_permissions(Sender::Player(PLAYER), "wound 40", manage),
        "Witness 40"
    );
    assert_eq!(f.health(), 40.0, "the command ran before it replied");
    assert!(!f.runtime.has_pending_work());

    assert_eq!(
        f.command_with_permissions(Sender::Console, "wound 40", manage),
        "not a player"
    );
    assert_eq!(f.command(Sender::Console, "account nobody"), "no player");
    assert_eq!(
        f.command(Sender::Player(PLAYER), "client-only"),
        "Unknown command!",
        "a client console command is not a Remote Admin command"
    );
    f.runtime.shutdown_with_bus(f.server.plugin_events());
}
