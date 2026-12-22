//! `mapeditor` (`mer`, `mp`): the built-in port of ProjectMER's commands.

use sl_admin::permissions::perm;

use super::Entry;
use crate::admin::command::{CommandDef, Outcome, Registry};
use crate::admin::{Ctx, Sender};
use crate::map_editor::CREATABLE;

pub fn commands() -> Vec<Entry> {
    vec![Entry::new(
        "SLRusted.MapEditorCommand",
        CommandDef::new("mapeditor", "Loads and edits custom maps.", map_editor)
            .aliases(&["mer", "mp"])
            .usage(&["list/load/unload/create/delete/save"])
            .subcommands(subcommands),
    )]
}

fn subcommands() -> Registry {
    Registry::of([
        CommandDef::new("list", "Lists maps and schematics.", list).aliases(&["li", "ls"]),
        CommandDef::new("load", "Loads a map.", load)
            .aliases(&["l"])
            .usage(&["Map"]),
        CommandDef::new("unload", "Unloads a map, or all of them.", unload)
            .aliases(&["unl"])
            .usage(&["Map (Optional)"]),
        CommandDef::new(
            "create",
            "Creates an object or schematic where you are looking.",
            create,
        )
        .aliases(&["cr", "spawn"])
        .usage(&["Object", "X Y Z (Optional)"]),
        CommandDef::new("delete", "Deletes the object you are looking at.", delete)
            .aliases(&["del", "remove", "rm"])
            .usage(&["ID (Optional)"]),
        CommandDef::new("save", "Saves created objects to a map.", save)
            .aliases(&["s"])
            .usage(&["Map"]),
    ])
}

fn map_editor(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    subcommands().execute_parent(args, sender, ctx, |_, _, _| {
        let commands: Vec<_> = subcommands()
            .all()
            .iter()
            .map(|c| {
                format!(
                    "\n- {} ({}): {}",
                    c.name,
                    c.aliases.join(", "),
                    c.description
                )
            })
            .collect();
        (
            false,
            format!("Please enter a valid subcommand:{}", commands.concat()),
        )
    })
}

fn outcome(result: Result<String, String>) -> Outcome {
    match result {
        Ok(text) => (true, text),
        Err(text) => (false, text),
    }
}

fn list(_: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    outcome(
        ctx.check_permission(sender, perm::FACILITY_MANAGEMENT)
            .map(|()| ctx.session.map_editor().list()),
    )
}

/// Map and schematic names may contain spaces.
fn name(args: &[&str]) -> Result<String, String> {
    if args.is_empty() {
        return Err("You need to provide a map name!".to_owned());
    }
    Ok(args.join(" "))
}

fn load(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    outcome(
        ctx.check_permission(sender, perm::FACILITY_MANAGEMENT)
            .and_then(|()| ctx.session.load_custom_map(&name(args)?)),
    )
}

fn save(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    outcome(
        ctx.check_permission(sender, perm::FACILITY_MANAGEMENT)
            .and_then(|()| ctx.session.save_custom_map(&name(args)?)),
    )
}

fn unload(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(error) = ctx.check_permission(sender, perm::FACILITY_MANAGEMENT) {
        return (false, error);
    }
    let editor = ctx.session.map_editor();
    if args.is_empty() {
        editor.unload_all();
        return (true, "Unloaded all maps!".to_owned());
    }
    let name = args.join(" ");
    if editor.unload(&name) {
        (true, format!("Unloaded {name} map!"))
    } else {
        (false, format!("{name} map is not loaded!"))
    }
}

fn create(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(error) = ctx.check_permission(sender, perm::FACILITY_MANAGEMENT) {
        return (false, error);
    }
    if args.is_empty() {
        let objects: Vec<_> = CREATABLE.iter().map(|(n, _)| format!("\n- {n}")).collect();
        return (
            true,
            format!(
                "List of all spawnable objects:{}\nTo spawn a schematic, use its name.",
                objects.concat()
            ),
        );
    }
    // The last three arguments are a position when all of them are numbers.
    let numbers: Option<Vec<f32>> = (args.len() >= 4)
        .then(|| {
            args[args.len() - 3..]
                .iter()
                .map(|a| a.parse().ok().filter(|v: &f32| v.is_finite()))
                .collect()
        })
        .flatten();
    let (what, position) = match numbers.as_deref() {
        Some(&[x, y, z]) => (args[..args.len() - 3].join(" "), [x, y, z]),
        _ => {
            let Sender::Player(conn) = sender else {
                return (
                    false,
                    "From the console, a position is required: create <object> <x> <y> <z>"
                        .to_owned(),
                );
            };
            let Some(hit) = ctx.session.looked_at(*conn) else {
                return (
                    false,
                    "Couldn't find a valid surface on which the object could be spawned!"
                        .to_owned(),
                );
            };
            (args.join(" "), hit.point)
        }
    };
    outcome(ctx.session.create_custom_object(&what, position))
}

fn delete(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(error) = ctx.check_permission(sender, perm::FACILITY_MANAGEMENT) {
        return (false, error);
    }
    let id = match (args.first(), sender) {
        (Some(id), _) => (*id).to_owned(),
        (None, Sender::Player(conn)) => {
            let owner = ctx.session.looked_at(*conn).and_then(|hit| {
                ctx.session
                    .map_editor()
                    .owner_of(hit.group)
                    .map(str::to_owned)
            });
            match owner {
                Some(id) => id,
                None => {
                    return (
                        false,
                        "You aren't looking at any Map Editor object!".to_owned(),
                    );
                }
            }
        }
        (None, _) => {
            return (
                false,
                "From the console, an object ID is required.".to_owned(),
            );
        }
    };
    outcome(ctx.session.map_editor().delete(&id))
}
