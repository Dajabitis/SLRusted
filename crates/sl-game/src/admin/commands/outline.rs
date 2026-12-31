use sl_admin::permissions::perm;

use super::Entry;
use crate::admin::{
    Ctx, Sender,
    command::{CommandDef, Outcome, Registry},
    targets,
    text::{parse_bool, parse_float},
};
use crate::session::AdminOutline;

pub(super) fn command() -> Entry {
    Entry::new(
        "OutlineCommand",
        CommandDef::new("outline", "Manage player outlines.", execute)
            .aliases(&["outlineeffect"])
            .usage(&["add/remove"])
            .subcommands(subcommands),
    )
}

fn subcommands() -> Registry {
    Registry::of([
        CommandDef::new("add", "Adds an outline visible to everyone.", add).usage(&[
            "%player%",
            "Priority",
            "Color",
            "Thickness",
            "Shrink",
            "SeeThroughWalls",
            "Fill",
        ]),
        CommandDef::new("remove", "Removes outlines from selected players.", remove)
            .usage(&["%player%", "ID/all"]),
    ])
}

fn execute(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(error) = ctx.check_permission(sender, perm::EFFECTS) {
        return (false, error);
    }
    subcommands().execute_parent(args, sender, ctx, |_, _, _| {
        (false, "Usage: outline add/remove".to_owned())
    })
}

fn add(args: &[&str], _: &Sender, ctx: &mut Ctx) -> Outcome {
    let targets = targets::process(ctx, args, 0, false);
    let Some([priority, color, thickness, shrink, walls, fill]) = targets.rest.as_deref() else {
        return (false, "Usage: outline add <player> <priority> <hex color> <thickness> <shrink> <see through walls> <fill>".to_owned());
    };
    let color = color.strip_prefix('#').unwrap_or(color);
    let (
        Ok(priority),
        Some(color),
        Some(thickness),
        Some(shrink),
        Some(see_through_walls),
        Some(fill),
    ) = (
        priority.parse(),
        crate::admin_toys::parse_html_color(&format!("#{color}")),
        parse_float(thickness),
        parse_float(shrink),
        parse_bool(walls),
        parse_bool(fill),
    )
    else {
        return (false, "Invalid outline parameters.".to_owned());
    };
    if !thickness.is_finite() || !shrink.is_finite() {
        return (false, "Outline dimensions must be finite.".to_owned());
    }
    let outline = AdminOutline {
        priority,
        color,
        thickness,
        shrink,
        see_through_walls,
        fill,
    };
    let mut ids = Vec::new();
    let total = targets.players.len();
    for player in targets.players {
        let Some(handle) = ctx.players.get(player) else {
            continue;
        };
        if let Some(id) = ctx.session.admin_add_outline(
            player,
            handle.net_id,
            outline,
            ctx.world,
            ctx.server,
            ctx.now,
        ) {
            ids.push(id.to_string());
        }
    }
    (
        !ids.is_empty(),
        format!(
            "Given outline to {}/{total} players with ids ({})",
            ids.len(),
            ids.join(",")
        ),
    )
}

fn remove(args: &[&str], _: &Sender, ctx: &mut Ctx) -> Outcome {
    let targets = targets::process(ctx, args, 0, false);
    let Some([id]) = targets.rest.as_deref() else {
        return (false, "Usage: outline remove <player> <id/all>".to_owned());
    };
    let id = if id.eq_ignore_ascii_case("all") {
        None
    } else {
        let Ok(id) = id.parse() else {
            return (false, "Invalid outline ID.".to_owned());
        };
        Some(id)
    };
    let total = targets.players.len();
    let count = targets
        .players
        .into_iter()
        .filter(|&player| {
            ctx.session
                .admin_remove_outline(player, id, ctx.world, ctx.server, ctx.now)
        })
        .count();
    (
        count != 0,
        format!("Removed outline from {count}/{total} players"),
    )
}
