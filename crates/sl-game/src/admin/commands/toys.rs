//! Admin toy commands: `SpawnToyCommand` (`spawntoy`) and `DestroyToyCommand` (`destroytoy`).
//!
//! The toys themselves live in [`crate::admin_toys`]: this module only checks the permission,
//! picks the prefab by its `CommandName` and reports what happened.

use sl_admin::logs::{LogType, Module};
use sl_admin::permissions::perm;

use super::Entry;
use crate::admin::command::{CommandDef, Outcome};
use crate::admin::{Ctx, Sender};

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
