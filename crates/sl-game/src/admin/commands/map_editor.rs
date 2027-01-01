//! `mapeditor` (`mer`, `mp`): the built-in port of ProjectMER's commands.

use sl_admin::perm::map_editor_permission;

use super::Entry;
use crate::admin::command::{CommandDef, Outcome, Registry};
use crate::admin::{Ctx, Sender};
use sl_map_editor::{CREATABLE, Look, MapEditor, TransformPart};
use sl_net::ConnectionId;

pub fn commands() -> Vec<Entry> {
    vec![Entry::new(
        "SLRusted.MapEditorCommand",
        CommandDef::new("mapeditor", "Loads and edits custom maps.", map_editor)
            .aliases(&["mer", "mp"])
            .usage(&["toolgun/create/select/modify/load/save/..."])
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
        CommandDef::new("merge", "Merges maps into one file.", merge).usage(&[
            "Output Map",
            "Map",
            "Map...",
        ]),
        CommandDef::new(
            "objimport",
            "Turns an .obj mesh from the Schematics folder into a schematic.",
            import_mesh,
        )
        .aliases(&["obj"])
        .usage(&["File", "Scale/solid/noflip/overwrite (Optional)"]),
        CommandDef::new("diff", "Shows what saving would change.", diff).usage(&["Map (Optional)"]),
        CommandDef::new("toolgun", "Gives or takes the Tool Gun.", tool_gun).aliases(&["tg"]),
        CommandDef::new("select", "Selects the object you are looking at.", select)
            .aliases(&["sel", "choose"])
            .usage(&["ID (Optional)"]),
        CommandDef::new("position", "Moves the selected object.", position)
            .aliases(&["pos"])
            .usage(&["set/add/bring/grab", "X Y Z"]),
        CommandDef::new("rotation", "Rotates the selected object.", rotation)
            .aliases(&["rot"])
            .usage(&["set/add", "X Y Z"]),
        CommandDef::new("scale", "Scales the selected object.", scale)
            .aliases(&["scl"])
            .usage(&["set/add", "X Y Z"]),
        CommandDef::new(
            "modify",
            "Shows or changes the selected object's properties.",
            modify,
        )
        .aliases(&["mod"])
        .usage(&["Property (Optional)", "Value"]),
        CommandDef::new("undo", "Reverts your last change.", undo).aliases(&["u"]),
        CommandDef::new("redo", "Applies an undone change again.", redo).aliases(&["re"]),
        CommandDef::new("copy", "Copies the selected object.", copy).aliases(&["cp"]),
        CommandDef::new("paste", "Pastes where you are looking.", paste).aliases(&["pa"]),
        CommandDef::new("snap", "Snaps objects to a grid.", snap)
            .aliases(&["grid"])
            .usage(&["Size/off (Optional)"]),
        CommandDef::new(
            "align",
            "Turns created objects to the surface they are on.",
            align,
        )
        .aliases(&["al"]),
        CommandDef::new(
            "indicators",
            "Shows or hides invisible objects.",
            indicators,
        )
        .aliases(&["ind", "showindicators", "si"]),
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

/// `command` is the name of the subcommand, not the alias used.
fn allowed(sender: &Sender, ctx: &Ctx, command: &str) -> Result<(), String> {
    ctx.check_named_permission(sender, &map_editor_permission(command))
}

/// The player running a command that works on their selection, and what they look at.
fn user(sender: &Sender, ctx: &mut Ctx, command: &str) -> Result<(ConnectionId, Look), String> {
    allowed(sender, ctx, command)?;
    let Sender::Player(conn) = sender else {
        return Err("This command can't be run from the server console.".to_owned());
    };
    let look = ctx.session.editor_look(*conn);
    Ok((*conn, look.ok_or("You need to be alive to do this.")?))
}

/// Map and schematic names may contain spaces.
fn name(args: &[&str]) -> Result<String, String> {
    if args.is_empty() {
        return Err("You need to provide a map name!".to_owned());
    }
    Ok(args.join(" "))
}

fn list(_: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    outcome(allowed(sender, ctx, "list").map(|()| ctx.session.map_editor().list()))
}

fn load(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    outcome(allowed(sender, ctx, "load").and_then(|()| ctx.session.map_editor().load(&name(args)?)))
}

fn save(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    outcome(allowed(sender, ctx, "save").and_then(|()| ctx.session.map_editor().save(&name(args)?)))
}

fn merge(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    outcome(allowed(sender, ctx, "merge").and_then(|()| match args {
        [output, first, second, more @ ..] => {
            let inputs = [&[*first, *second], more].concat();
            ctx.session.map_editor().merge(output, &inputs)
        }
        _ => Err("Usage: mp merge <output map> <map> <map> ...".to_owned()),
    }))
}

fn import_mesh(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    outcome(
        allowed(sender, ctx, "objimport").and_then(|()| ctx.session.map_editor().import_mesh(args)),
    )
}

fn diff(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    let map = (!args.is_empty()).then(|| args.join(" "));
    outcome(
        allowed(sender, ctx, "diff").and_then(|()| ctx.session.map_editor().diff(map.as_deref())),
    )
}

fn unload(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(error) = allowed(sender, ctx, "unload") {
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

/// Three numbers. For a scale one is enough: it is every side's.
fn part_vector(part: TransformPart, args: &[&str]) -> Option<[f32; 3]> {
    match (part, args) {
        (TransformPart::Scale, [all]) => vector(&[*all; 3]),
        _ => vector(args),
    }
}

fn vector(args: &[&str]) -> Option<[f32; 3]> {
    let [x, y, z] = args else { return None };
    let number = |a: &str| a.parse().ok().filter(|v: &f32| v.is_finite());
    Some([number(x)?, number(y)?, number(z)?])
}

fn create(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    outcome(try_create(args, sender, ctx))
}

fn try_create(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Result<String, String> {
    allowed(sender, ctx, "create")?;
    if args.is_empty() {
        let objects: Vec<_> = CREATABLE.iter().map(|(n, _)| format!("\n- {n}")).collect();
        return Ok(format!(
            "List of all spawnable objects:{}\nTo spawn a schematic, use its name.",
            objects.concat()
        ));
    }
    let conn = match sender {
        Sender::Player(conn) => Some(*conn),
        _ => None,
    };
    // The last three arguments are a position when all of them are numbers.
    let split = args.len().saturating_sub(3);
    let (what, at) = match vector(&args[split..]).filter(|_| split > 0) {
        Some(point) => (args[..split].join(" "), ctx.session.editor_point(point)),
        None if conn.is_none() => {
            return Err(
                "From the console, a position is required: create <object> <x> <y> <z>".to_owned(),
            );
        }
        None => (
            args.join(" "),
            user(sender, ctx, "create")?
                .1
                .hit
                .ok_or("Couldn't find a valid surface on which the object could be spawned!")?,
        ),
    };
    let created = ctx.session.map_editor().create(conn, &what, &at)?;
    Ok(created.1)
}

fn delete(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    outcome(try_delete(args, sender, ctx))
}

fn try_delete(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Result<String, String> {
    allowed(sender, ctx, "delete")?;
    let conn = match sender {
        Sender::Player(conn) => Some(*conn),
        _ => None,
    };
    let id = match (args.first(), conn) {
        (Some(id), _) => (*id).to_owned(),
        (None, None) => return Err("From the console, an object ID is required.".to_owned()),
        (None, Some(_)) => {
            let (_, look) = user(sender, ctx, "delete")?;
            ctx.session
                .map_editor()
                .target(&look)
                .ok_or("You aren't looking at any Map Editor object!")?
        }
    };
    ctx.session.map_editor().delete(conn, &id)
}

/// Runs an edit for the player who sent the command.
fn edit(
    sender: &Sender,
    ctx: &mut Ctx,
    command: &str,
    run: impl FnOnce(&mut MapEditor, ConnectionId, &Look) -> Result<String, String>,
) -> Outcome {
    outcome(
        user(sender, ctx, command)
            .and_then(|(conn, look)| run(ctx.session.map_editor(), conn, &look)),
    )
}

fn select(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    edit(sender, ctx, "select", |editor, conn, look| {
        editor.select(conn, args.first().copied(), look)
    })
}

fn position(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    match args.first().map(|a| a.to_ascii_lowercase()).as_deref() {
        Some("bring" | "b") => edit(sender, ctx, "position", |e, conn, look| e.bring(conn, look)),
        Some("grab" | "g") => edit(sender, ctx, "position", |e, conn, look| e.grab(conn, look)),
        _ => transform(TransformPart::Position, args, sender, ctx),
    }
}

fn rotation(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    transform(TransformPart::Rotation, args, sender, ctx)
}

fn scale(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    transform(TransformPart::Scale, args, sender, ctx)
}

fn transform(part: TransformPart, args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    let command = match part {
        TransformPart::Position => "position",
        TransformPart::Rotation => "rotation",
        TransformPart::Scale => "scale",
    };
    edit(sender, ctx, command, |editor, conn, _| {
        let value = match args.split_first() {
            None => None,
            Some((verb, rest)) => {
                let (relative, numbers) = match verb.to_ascii_lowercase().as_str() {
                    "set" | "s" => (false, rest),
                    "add" | "a" => (true, rest),
                    _ => (false, args),
                };
                let value = part_vector(part, numbers)
                    .ok_or("Usage: set <x> <y> <z>, or add <x> <y> <z>")?;
                Some((value, relative))
            }
        };
        editor.transform(conn, part, value)
    })
}

fn modify(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    edit(sender, ctx, "modify", |editor, conn, _| {
        editor.modify(conn, args)
    })
}

fn undo(_: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    edit(sender, ctx, "undo", |editor, conn, _| editor.undo(conn))
}

fn redo(_: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    edit(sender, ctx, "redo", |editor, conn, _| editor.redo(conn))
}

fn copy(_: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    edit(sender, ctx, "copy", |editor, conn, look| {
        editor.copy(conn, look)
    })
}

fn paste(_: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    edit(sender, ctx, "paste", |editor, conn, look| {
        editor.paste(conn, look)
    })
}

fn snap(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    edit(sender, ctx, "snap", |editor, conn, _| match args {
        [] => Ok(editor.toggle_snap(conn)),
        ["off", ..] => Ok(editor.set_snap(conn, None)),
        [size, ..] => size
            .parse()
            .ok()
            .filter(|size: &f32| (0.01..=100.0).contains(size))
            .map(|size| editor.set_snap(conn, Some(size)))
            .ok_or_else(|| "Usage: mp snap [size from 0.01 to 100 | off]".to_owned()),
    })
}

fn align(_: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    edit(sender, ctx, "align", |editor, conn, _| {
        Ok(editor.toggle_align(conn).to_owned())
    })
}

fn indicators(_: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    outcome(
        allowed(sender, ctx, "indicators")
            .map(|()| ctx.session.map_editor().toggle_indicators().to_owned()),
    )
}

fn tool_gun(_: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    outcome(user(sender, ctx, "toolgun").and_then(|(conn, _)| {
        ctx.session
            .toggle_tool_gun(conn, ctx.players, ctx.world, ctx.server, ctx.now)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_subcommand_has_its_permission() {
        let names: Vec<String> = subcommands()
            .all()
            .iter()
            .map(|command| command.name.to_string())
            .collect();
        assert_eq!(names, sl_admin::perm::MAP_EDITOR_COMMANDS);
    }

    #[test]
    fn one_number_scales_every_side() {
        let read = |part, text: &str| part_vector(part, &text.split(' ').collect::<Vec<_>>());
        assert_eq!(read(TransformPart::Scale, "0.2"), Some([0.2; 3]));
        assert_eq!(read(TransformPart::Scale, "1 2 3"), Some([1.0, 2.0, 3.0]));
        assert_eq!(read(TransformPart::Scale, "big"), None);
        assert_eq!(read(TransformPart::Position, "0.2"), None);
    }
}
