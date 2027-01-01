//! Read-only inspection of replicated identities. Rust has no Unity reflection graph.

use sl_admin::permissions::perm;
use sl_net::{ConnectionId, world::NetObject};

use super::Entry;
use crate::admin::{
    Ctx, Sender,
    command::{CommandDef, Outcome, Registry},
};

const MAX_SELECTION: usize = 32;
const MAX_FIELDS: usize = 8;
const OBJECT_FIELDS: &[&str] = &[
    "netid",
    "assetid",
    "sceneid",
    "position",
    "rotation",
    "scale",
    "components",
];
const COMPONENT_FIELDS: &[&str] = &[
    "index",
    "syncmode",
    "syncdirection",
    "syncvars",
    "synclists",
];

#[derive(Clone, Copy, PartialEq, Eq)]
struct Inspector(Option<(ConnectionId, u64)>);

pub(crate) struct Selection {
    owner: Inspector,
    objects: Vec<u32>,
    component: Option<usize>,
    field: Option<String>,
}

pub(super) fn command() -> Entry {
    Entry::new(
        "StripdownCommand",
        CommandDef::new(
            "stripdown",
            "Inspects replicated network identities and component metadata.",
            execute,
        )
        .usage(&["object/component/value/print"])
        .subcommands(subcommands),
    )
}

fn subcommands() -> Registry {
    Registry::of([
        CommandDef::new("object", "Selects replicated objects.", object)
            .usage(&["NetworkIdentity / net:<id> / asset:<id>"]),
        CommandDef::new(
            "component",
            "Selects a network component by index.",
            component,
        )
        .usage(&["Index"]),
        CommandDef::new("value", "Selects an inspectable field.", value).usage(&["Field"]),
        CommandDef::new("print", "Prints the selected fields.", print)
            .usage(&["Fields (optional)"]),
    ])
}

fn inspector(ctx: &Ctx, sender: &Sender) -> Option<Inspector> {
    match sender {
        Sender::Console => Some(Inspector(None)),
        Sender::Player(conn) if ctx.players.get(*conn).is_some() => Some(Inspector(Some((
            *conn,
            ctx.session.plugin_player_incarnation(*conn),
        )))),
        _ => None,
    }
}

fn execute(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    if let Err(error) = ctx.check_permission(sender, perm::PERMISSIONS_MANAGEMENT) {
        return (false, error);
    }
    if inspector(ctx, sender).is_none() {
        return (false, "No valid receiver found.".to_owned());
    }
    subcommands().execute_parent(args, sender, ctx, |_, _, _| {
        (
            false,
            "Usage: stripdown object/component/value/print".to_owned(),
        )
    })
}

fn public_object(world: &sl_net::world::World, id: u32, object: &NetObject) -> bool {
    !object.server_only && !object.force_hidden && world.private_visual_recipient(id).is_none()
}

fn object(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    let [query] = args else {
        return (
            false,
            "Usage: stripdown object NetworkIdentity / net:<id> / asset:<id>".to_owned(),
        );
    };
    let query = query.to_ascii_lowercase();
    let selector = query
        .split_once(':')
        .and_then(|(kind, id)| Some((kind, id.parse::<u32>().ok()?)));
    let all = matches!(query.as_str(), "networkidentity" | "mirror.networkidentity");
    if !all && !selector.is_some_and(|(kind, _)| matches!(kind, "net" | "asset")) {
        return (
            false,
            "Use a replicated identity type, net:<id>, or asset:<id>.".to_owned(),
        );
    }
    let mut objects: Vec<_> = ctx
        .world
        .objects()
        .filter(|&(id, object)| {
            public_object(ctx.world, id, object)
                && (all
                    || selector.is_some_and(|(kind, key)| {
                        if kind == "net" {
                            id == key
                        } else {
                            object.asset_id == key
                        }
                    }))
        })
        .take(MAX_SELECTION + 1)
        .map(|(id, _)| id)
        .collect();
    let truncated = objects.len() > MAX_SELECTION;
    objects.truncate(MAX_SELECTION);
    let count = objects.len();
    let Some(owner) = inspector(ctx, sender) else {
        return (false, "No valid receiver found.".to_owned());
    };
    ctx.session.stripdown = Some(Selection {
        owner,
        objects,
        component: None,
        field: None,
    });
    let suffix = if truncated {
        " (selection limit reached)"
    } else {
        ""
    };
    (
        count != 0,
        format!("Selected {count} replicated objects{suffix}."),
    )
}

fn selection<'a>(ctx: &'a mut Ctx, sender: &Sender) -> Option<&'a mut Selection> {
    let owner = inspector(ctx, sender)?;
    ctx.session
        .stripdown
        .as_mut()
        .filter(|selection| selection.owner == owner)
}

fn component(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    let [index] = args else {
        return (false, "Usage: stripdown component <index>".to_owned());
    };
    let Ok(index) = index.parse::<u8>() else {
        return (false, "Invalid network component index.".to_owned());
    };
    let Some(selection) = selection(ctx, sender) else {
        return (false, "Select replicated objects first.".to_owned());
    };
    selection.component = Some(usize::from(index));
    selection.field = None;
    (true, format!("Selected component index {index}."))
}

fn value(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    let [field] = args else {
        return (false, "Usage: stripdown value <field>".to_owned());
    };
    let Some(selection) = selection(ctx, sender) else {
        return (false, "Select replicated objects first.".to_owned());
    };
    let field = field.to_ascii_lowercase();
    if !fields(selection.component).contains(&field.as_str()) {
        return (
            false,
            format!(
                "Available fields: {}",
                fields(selection.component).join(", ")
            ),
        );
    }
    selection.field = Some(field.clone());
    (true, format!("Selected {field}."))
}

fn fields(component: Option<usize>) -> &'static [&'static str] {
    if component.is_some() {
        COMPONENT_FIELDS
    } else {
        OBJECT_FIELDS
    }
}

fn print(args: &[&str], sender: &Sender, ctx: &mut Ctx) -> Outcome {
    let Some(owner) = inspector(ctx, sender) else {
        return (false, "No valid receiver found.".to_owned());
    };
    let Some(selection) = ctx
        .session
        .stripdown
        .as_ref()
        .filter(|selection| selection.owner == owner)
    else {
        return (false, "Select replicated objects first.".to_owned());
    };
    let names = if args.is_empty() {
        vec![
            selection
                .field
                .as_deref()
                .unwrap_or(if selection.component.is_some() {
                    "index"
                } else {
                    "netid"
                })
                .to_owned(),
        ]
    } else {
        args.iter().map(|arg| arg.to_ascii_lowercase()).collect()
    };
    if names.len() > MAX_FIELDS
        || names
            .iter()
            .any(|name| !fields(selection.component).contains(&name.as_str()))
    {
        return (
            false,
            format!(
                "Available fields: {}",
                fields(selection.component).join(", ")
            ),
        );
    }
    let mut lines = Vec::new();
    for &id in &selection.objects {
        let Some(object) = ctx
            .world
            .get(id)
            .filter(|object| public_object(ctx.world, id, object))
        else {
            continue;
        };
        let row: Vec<_> = names
            .iter()
            .filter_map(|field| {
                read(id, object, selection.component, field).map(|value| format!("{field}={value}"))
            })
            .collect();
        if !row.is_empty() {
            lines.push(format!("{id}: {}", row.join(" ")));
        }
    }
    if lines.is_empty() {
        (
            false,
            "No selected live objects contain those fields.".to_owned(),
        )
    } else {
        (true, lines.join("\n"))
    }
}

fn read(id: u32, object: &NetObject, component: Option<usize>, field: &str) -> Option<String> {
    if let Some(index) = component {
        let state = object.components.get(index)?.state();
        return Some(match field {
            "index" => index.to_string(),
            "syncmode" => format!("{:?}", state.sync_mode),
            "syncdirection" => format!("{:?}", state.sync_direction),
            "syncvars" => state.sync_vars.len().to_string(),
            "synclists" => state.lists.len().to_string(),
            _ => return None,
        });
    }
    Some(match field {
        "netid" => id.to_string(),
        "assetid" => object.asset_id.to_string(),
        "sceneid" => object.scene_id.to_string(),
        "position" => format!("{:?}", object.position),
        "rotation" => format!("{:?}", object.rotation),
        "scale" => format!("{:?}", object.scale),
        "components" => object.components.len().to_string(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stripdown_exposes_metadata_without_raw_component_values() {
        let component = mirror_proto::component::ComponentState::default();
        let object = NetObject::new(1, 2, vec![Box::new(component)]);
        assert_eq!(read(3, &object, None, "netid").as_deref(), Some("3"));
        assert_eq!(read(3, &object, Some(0), "syncvars").as_deref(), Some("0"));
        assert!(read(3, &object, Some(0), "values").is_none());
        assert!(read(3, &object, Some(1), "index").is_none());
    }
}
