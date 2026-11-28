//! Networked dummy players controlled through `DummiesCommand`.

use sl_admin::UserGroup;
use sl_admin::logs::{LogType, Module};
use sl_admin::permissions::perm;
use sl_net::ConnectionId;

use super::Entry;
use crate::admin::command::{CommandDef, Outcome, Registry};
use crate::admin::{Ctx, Sender, roles, targets};

pub fn commands() -> Vec<Entry> {
    vec![Entry::new(
        "DummiesCommand",
        CommandDef::new("dummies", "Controls dummies in the facility.", dummies)
            .aliases(&["dummy"])
            .usage(&["spawn/destroy/follow"])
            .subcommands(subcommands),
    )]
}

fn subcommands() -> Registry {
    Registry::of([
        CommandDef::new("action", "Executes an action on selected dummies.", action)
            .usage(&["%player%", "Module", "Action"]),
        CommandDef::new("destroy", "Spawns a dummy on the map.", destroy)
            .aliases(&["d", "kill", "remove"]),
        CommandDef::new("follow", "Makes a dummy un/follow you.", follow).aliases(&["f", "trail"]),
        CommandDef::new("spawn", "Spawns a dummy on the map.", spawn).aliases(&["s", "create"]),
    ])
}

/// `ActionDummyCommand`: execute matching actions on the selected dummies.
fn action(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(error) = ctx.check_permission(sender, perm::FACILITY_MANAGEMENT) {
        return (false, error);
    }
    if args.len() < 3 {
        return (
            false,
            "You must specify all arguments! (target, module, action)".to_owned(),
        );
    }
    let selected = targets::process(ctx, args, 0, false).players;
    let mut count = 0;
    for conn in selected {
        if ctx.players.is_dummy(conn) {
            count += ctx.session.execute_dummy_action(
                conn,
                args[1],
                args[2],
                ctx.players,
                ctx.world,
                ctx.server,
                ctx.now,
            );
        }
    }
    (
        true,
        format!(
            "Action requested on {count} dumm{}",
            if count == 1 { "y!" } else { "ies!" }
        ),
    )
}

/// `FollowDummyCommand` toggles a `PlayerFollower` on every selected dummy.
fn follow(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(error) = ctx.check_permission(sender, perm::FACILITY_MANAGEMENT) {
        return (false, error);
    }
    let Sender::Player(owner) = sender else {
        return (
            false,
            "This command can only be executed by a physical player.".to_owned(),
        );
    };
    if args.is_empty() {
        return (false, "You must specify a dummy to follow.".to_owned());
    }
    let selected: Vec<_> = targets::process(ctx, args, 0, false)
        .players
        .into_iter()
        .filter(|conn| ctx.players.is_dummy(*conn))
        .collect();
    let count = selected.len();
    for conn in selected {
        ctx.session.toggle_dummy_follow(conn, *owner);
    }
    (
        true,
        format!(
            "Done! The request affected {count} dumm{}",
            if count == 1 { "y!" } else { "ies!" }
        ),
    )
}

fn dummies(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    subcommands().execute_parent(args, sender, ctx, |_, _, _| {
        (
            false,
            "Please specify a valid subcommand (spawn/destroy/follow).".to_owned(),
        )
    })
}

/// `SpawnDummyCommand` and `DummyUtils.SpawnDummy`.
fn spawn(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(error) = ctx.check_permission(sender, perm::FACILITY_MANAGEMENT) {
        return (false, error);
    }
    let requested = if args.is_empty() {
        "Dummy".to_owned()
    } else {
        args.join(" ")
    };
    let nickname = crate::nickname::my_nick(&requested);
    let (conn, handle) = match ctx
        .players
        .spawn_dummy(ctx.world, ctx.server, &nickname, ctx.now)
    {
        Ok(result) => result,
        Err(error) => return (false, format!("Could not spawn a dummy: {error}")),
    };
    ctx.requests.dummy_hub_added = true;
    ctx.auth.on_dummy_added(conn);
    ctx.session.on_player_added(conn);
    ctx.session
        .set_scp079_ids(conn, handle.player_id, handle.net_id);
    ctx.session.set_nickname(conn, nickname);
    let _ = ctx
        .session
        .on_ready_client(conn, ctx.players, ctx.world, ctx.server, ctx.now);
    ctx.roles.on_player_added(conn);
    let group = UserGroup {
        badge_text: "Dummy".to_owned(),
        badge_color: "pumpkin".to_owned(),
        cover: true,
        required_kick_power: u8::MAX,
        ..Default::default()
    };
    roles::set_group(ctx, conn, Some(group), true, false);
    ctx.server_log(
        Module::Administrative,
        &format!(
            "{} has spawned a dummy with the nickname {requested}.",
            ctx.log_name(sender)
        ),
        LogType::RemoteAdminActivityMisc,
    );
    (true, "A dummy has been spawned.".to_owned())
}

fn remove_dummy(ctx: &mut Ctx, conn: ConnectionId) {
    ctx.requests.dummy_hub_removed = true;
    let net_id = ctx.players.get(conn).map(|handle| handle.net_id);
    ctx.session.on_disconnected(conn, net_id);
    ctx.auth.on_disconnected(conn);
    ctx.roles.on_disconnected(conn);
    ctx.players
        .on_disconnected(ctx.world, ctx.server, conn, ctx.now);
}

/// `DestroyDummyCommand`.
fn destroy(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(error) = ctx.check_permission(sender, perm::FACILITY_MANAGEMENT) {
        return (false, error);
    }
    let Some(first) = args.first() else {
        return (false, "You must specify a dummy to destroy.".to_owned());
    };
    if first.eq_ignore_ascii_case("all") {
        for conn in ctx.players.dummies().to_vec() {
            remove_dummy(ctx, conn);
        }
        ctx.server_log(
            Module::Administrative,
            &format!("{} has destroyed all dummies.", ctx.log_name(sender)),
            LogType::RemoteAdminActivityMisc,
        );
        return (true, "All dummies have been destroyed.".to_owned());
    }
    let selected: Vec<_> = targets::process(ctx, args, 0, false)
        .players
        .into_iter()
        .filter(|conn| ctx.players.is_dummy(*conn))
        .collect();
    let count = selected.len();
    for conn in selected {
        remove_dummy(ctx, conn);
    }
    ctx.server_log(
        Module::Administrative,
        &format!(
            "{} administratively destroyed {count} dummies.",
            ctx.log_name(sender)
        ),
        LogType::RemoteAdminActivityGameChanging,
    );
    (
        true,
        format!(
            "Done! The request affected {count} dumm{}",
            if count == 1 { "y!" } else { "ies!" }
        ),
    )
}
