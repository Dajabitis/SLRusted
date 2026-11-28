//! Admin toy commands: `SpawnToyCommand` (`spawntoy`), `DestroyToyCommand` (`destroytoy`) and
//! `SSSExampleCommand` (`sssimplementationexample`), whose spawner examples are the vanilla
//! in-game toy editors.
//!
//! The toys themselves live in [`crate::admin_toys`]: this module only checks the permission,
//! picks the prefab by its `CommandName` and reports what happened.

use sl_admin::logs::{LogType, Module};
use sl_admin::permissions::perm;

use super::Entry;
use crate::admin::command::{CommandDef, Outcome};
use crate::admin::{Ctx, Sender};
use crate::admin_toys::ToyKind;

pub fn commands() -> Vec<Entry> {
    vec![
        Entry::new(
            "SpawnToyCommand",
            CommandDef::new("spawntoy", "Spawns an admin toy.", spawn_toy)
                .usage(&["Target toy (Optional, will list all available toys if not provided)"]),
        ),
        Entry::new(
            "DestroyToyCommand",
            CommandDef::new(
                "destroytoy",
                "Despawns a toy placed by an admin.",
                destroy_toy,
            )
            .usage(&["NetID of toy to remove."]),
        ),
        Entry::new(
            "SSSExampleCommand",
            CommandDef::new(
                "sssimplementationexample",
                "Allows to active server specific settings implementation example.",
                sss_example,
            )
            .aliases(&["sssexample"])
            .usage(&["Example index (Optional, will list all available examples if not provided)"]),
        ),
        Entry::new(
            "VisualizeCollidersCommand",
            CommandDef::new(
                "visualizecolliders",
                "Toggles box collider visualization in the current room.",
                visualize_colliders,
            )
            .aliases(&["visualisecolliders", "viscols"]),
        ),
    ]
}

/// `SpawnToyCommand`.
fn spawn_toy(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(e) = ctx.check_permission(sender, perm::FACILITY_MANAGEMENT) {
        return (false, e);
    }
    let Sender::Player(conn) = sender else {
        return (false, "Only players can run this command.".to_owned());
    };
    let text = args.first().copied().unwrap_or("list");
    if text == "list" {
        let mut response = String::from("List of toys:");
        for command in ctx.session.admin_toy_commands() {
            response.push_str("\n- ");
            response.push_str(command);
        }
        return (true, response);
    }
    let Some(kind) = ctx.session.admin_toy_kind(text) else {
        return (false, format!("Toy \"{text}\" not found!"));
    };
    let net_id = match ctx
        .session
        .spawn_admin_toy(*conn, kind, args, ctx.world, ctx.server, ctx.now)
    {
        Ok(net_id) => net_id,
        Err(e) => return (false, e.to_string()),
    };
    let name = ctx.session.admin_toy_name(net_id).unwrap_or_default();
    let text = format!(
        "{} spawned an admin toy: {} with NetID {}.",
        ctx.logged_name(*conn),
        name,
        net_id
    );
    ctx.server_log(
        Module::Administrative,
        &text,
        LogType::RemoteAdminActivityGameChanging,
    );
    (
        true,
        format!(
            "Toy \"{name}\" placed! You can remove it by using \"DESTROYTOY {net_id}\" command."
        ),
    )
}

/// `DestroyToyCommand`.
fn destroy_toy(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(e) = ctx.check_permission(sender, perm::FACILITY_MANAGEMENT) {
        return (false, e);
    }
    let Some(text) = args.first().copied() else {
        return (
            false,
            "Failed to parse NetID of the toy to destroy.".to_owned(),
        );
    };
    let Ok(net_id) = text.trim().parse::<u32>() else {
        return (
            false,
            "Failed to parse NetID of the toy to destroy.".to_owned(),
        );
    };
    let Some(name) = ctx.session.admin_toy_name(net_id) else {
        return (false, format!("{net_id} is not a valid toy NetID."));
    };
    let text = format!(
        "{} removed admin toy: {} ({}).",
        ctx.log_name(sender),
        name,
        net_id
    );
    ctx.server_log(
        Module::Administrative,
        &text,
        LogType::RemoteAdminActivityGameChanging,
    );
    ctx.session
        .destroy_admin_toy(net_id, ctx.world, ctx.server, ctx.now);
    (true, format!("Toy {net_id} successfully removed."))
}

/// `SSSExampleCommand`: list, activate by index, or `stop`.
fn sss_example(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(e) = ctx.check_permission(sender, perm::PERMISSIONS_MANAGEMENT) {
        ctx.log(format!(
            "sssexample by {}: denied (PermissionsManagement)",
            ctx.log_name(sender)
        ));
        return (false, e);
    }
    let Some(first) = args.first().copied() else {
        let mut response = String::from("Example implementations of server-specific setting:");
        for (i, name) in crate::session::sss::EXAMPLE_NAMES.iter().enumerate() {
            response.push_str(&format!("\n - ('{i}') - {name}"));
        }
        response
            .push_str("\n\nUse 'stop' as argument to deactivate current implementation example.");
        return (true, response);
    };
    let outcome = if first.eq_ignore_ascii_case("stop") {
        ctx.session
            .sss_deactivate(ctx.players, ctx.world, ctx.server, ctx.now)
    } else {
        let Ok(index) = first.parse::<usize>() else {
            return (
                false,
                "Invalid argument. Provide a number or 'stop' to deactivate current implementation example. Provide no arguments to list available examples.".to_owned(),
            );
        };
        ctx.session
            .sss_activate(index, ctx.players, ctx.server, ctx.now)
    };
    ctx.log(format!(
        "sssexample {first} by {}: {}",
        ctx.log_name(sender),
        if outcome.0 { "ok" } else { "refused" }
    ));
    outcome
}

/// `VisualizeCollidersCommand`: toggle visible, non-colliding primitive cubes over the box
/// colliders of the sender's current room.
fn visualize_colliders(_: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(e) = ctx.check_permission(sender, perm::FACILITY_MANAGEMENT) {
        return (false, e);
    }
    let Sender::Player(conn) = sender else {
        return (false, "You must be in-game to use this command!".to_owned());
    };
    if !ctx.session.role(*conn).is_some_and(|r| r.is_alive()) {
        return (
            false,
            "You need to be alive to run this command!".to_owned(),
        );
    }
    let Some(room) = ctx.session.current_room(*conn) else {
        return (false, "Current room not found.".to_owned());
    };
    if !ctx.session.has_admin_toy_kind(ToyKind::PrimitiveObject) {
        return (false, "Primitive template not found.".to_owned());
    }
    if ctx
        .session
        .clear_visualized_colliders(room, ctx.world, ctx.server, ctx.now)
    {
        return (true, "Colliders visualization turned off.".to_owned());
    }
    let count = ctx
        .session
        .visualize_room_colliders(room, *conn, ctx.world, ctx.server, ctx.now);
    (
        true,
        format!("Successfully visualized {count} box colliders."),
    )
}
