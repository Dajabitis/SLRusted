//! The editable properties of map objects, by section.

use super::lockers;
use crate::files::map::vector_text;
use crate::files::values;
use crate::files::yaml::Yaml;
use crate::object::Catalog;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Float,
    Int,
    Bool,
    Enum(&'static [(&'static str, i32)]),
    /// `PrimitiveFlags`.
    Flags,
    /// `DoorPermissionFlags`.
    Permissions,
    Color,
    Text,
    Vector,
    /// `ItemType`.
    Item,
    /// A list of `RoleTypeId`.
    Roles,
    /// A list of object ids.
    Ids,
    /// A locker's contents.
    Loot,
    /// A locker's compartments.
    Chambers,
    /// `ItemType` to weight; shown, edited in the file only.
    Weights,
}

#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub key: &'static str,
    pub kind: Kind,
    pub default: &'static str,
}

const fn field(key: &'static str, kind: Kind, default: &'static str) -> Field {
    Field { key, kind, default }
}

/// The light types the game's `LightSourceToy` renders; it turns the others into points.
const LIGHT_TYPES: &[(&str, i32)] = &[("Spot", 0), ("Directional", 1), ("Point", 2)];
const FLAGS: [&str; 4] = ["None", "Collidable", "Visible", "Collidable, Visible"];

const PRIMITIVE: &[Field] = &[
    field(
        "primitive_type",
        Kind::Enum(values::PRIMITIVE_TYPES),
        "Cube",
    ),
    field("color", Kind::Color, "#FF0000"),
    field("primitive_flags", Kind::Flags, "Collidable, Visible"),
];
const LIGHT: &[Field] = &[
    field("color", Kind::Color, "white"),
    field("intensity", Kind::Float, "1"),
    field("range", Kind::Float, "1"),
    field("shadows", Kind::Enum(values::LIGHT_SHADOWS), "Hard"),
    field("strength", Kind::Float, "0"),
    field("light_type", Kind::Enum(LIGHT_TYPES), "Point"),
    field("shape", Kind::Enum(values::LIGHT_SHAPES), "Cone"),
    field("spot_angle", Kind::Float, "30"),
    field("inner_spot_angle", Kind::Float, "0"),
];
const TEXT: &[Field] = &[
    field("text", Kind::Text, "Custom Text"),
    field("display_size", Kind::Vector, "(200.000, 50.000, 0.000)"),
];
const INTERACTABLE: &[Field] = &[
    field("collider_shape", Kind::Enum(values::COLLIDER_SHAPES), "Box"),
    field("interaction_duration", Kind::Float, "0"),
    field("is_locked", Kind::Bool, "false"),
];
const DOOR: &[Field] = &[
    field("door_type", Kind::Enum(values::DOOR_TYPES), "Lcz"),
    field("is_open", Kind::Bool, "false"),
    field("is_locked", Kind::Bool, "false"),
    field("required_permissions", Kind::Permissions, "None"),
    field("require_all", Kind::Bool, "true"),
];
const CAMERA: &[Field] = &[
    field("camera_type", Kind::Enum(values::CAMERA_TYPES), "Lcz"),
    field("label", Kind::Text, "CustomCamera"),
];
const GENERATOR: &[Field] = &[
    field("total_activation_time", Kind::Float, "125"),
    field("total_deactivation_time", Kind::Float, "125"),
    field("is_open", Kind::Bool, "false"),
    field("is_unlocked", Kind::Bool, "false"),
    field("engaged", Kind::Bool, "false"),
    field("activating", Kind::Bool, "false"),
    field("required_permissions", Kind::Permissions, "ArmoryLevelTwo"),
];
const TESLA: &[Field] = &[
    field("trigger_range", Kind::Float, "-1"),
    field("idle_range", Kind::Float, "-1"),
    field("windup_time", Kind::Float, "-1"),
    field("cooldown_time", Kind::Float, "-1"),
];
const ELEVATOR: &[Field] = &[
    field("top_offset", Kind::Vector, "(0.000, 10.000, 0.000)"),
    field("travel_time", Kind::Float, "5"),
    field("door_type", Kind::Enum(values::DOOR_TYPES), "Lcz"),
];
const PREFAB: &[Field] = &[field(
    "prefab_type",
    Kind::Enum(values::PREFAB_TYPES),
    "SimpleBoxes",
)];
const WORKSTATION: &[Field] = &[field("is_interactable", Kind::Bool, "true")];
const LOCKER: &[Field] = &[
    field(
        "locker_type",
        Kind::Enum(values::LOCKER_TYPES),
        "PedestalScp500",
    ),
    field("loot", Kind::Loot, ""),
    field("chambers", Kind::Chambers, ""),
];
const TARGET: &[Field] = &[field(
    "target_type",
    Kind::Enum(values::TARGET_TYPES),
    "ClassD",
)];
const ITEMS: &[Field] = &[
    field("item_type", Kind::Item, "Lantern"),
    field("items", Kind::Weights, ""),
    field("number_of_items", Kind::Int, "1"),
    field("can_be_picked_up", Kind::Bool, "true"),
    field("chance", Kind::Float, "100"),
    field("spawn_radius", Kind::Float, "0"),
];
const SPAWN: &[Field] = &[field("roles", Kind::Roles, "")];
const BLOCKER: &[Field] = &[
    field(
        "primitive_type",
        Kind::Enum(values::PRIMITIVE_TYPES),
        "Cube",
    ),
    field("items_allowed", Kind::Bool, "true"),
    field("bullets_allowed", Kind::Bool, "true"),
    field("roles", Kind::Roles, ""),
];
const TELEPORT: &[Field] = &[
    field("targets", Kind::Ids, ""),
    field("cooldown", Kind::Float, "5"),
];
const SCHEMATIC: &[Field] = &[field("schematic_name", Kind::Text, "")];

/// Every object has these; quick edit leaves them alone, they would move it to another room.
pub const PLACE: [Field; 2] = [
    field("room", Kind::Text, "Unknown"),
    field("index", Kind::Int, "-1"),
];

pub fn of(section: &str) -> &'static [Field] {
    match section {
        "primitives" => PRIMITIVE,
        "lights" => LIGHT,
        "doors" => DOOR,
        "texts" => TEXT,
        "interactables" => INTERACTABLE,
        "shooting_targets" => TARGET,
        "scp079_cameras" => CAMERA,
        "generators" => GENERATOR,
        "tesla_gates" => TESLA,
        "elevators" => ELEVATOR,
        "prefabs" => PREFAB,
        "workstations" => WORKSTATION,
        "lockers" => LOCKER,
        "item_spawnpoints" => ITEMS,
        "player_spawnpoints" => SPAWN,
        "player_blockers" => BLOCKER,
        "teleports" => TELEPORT,
        "schematics" => SCHEMATIC,
        _ => &[],
    }
}

impl Field {
    /// The C# property: `spot_angle` is `SpotAngle`.
    pub fn name(&self) -> String {
        self.key
            .split('_')
            .flat_map(|word| {
                let (first, rest) = word.split_at(word.len().min(1));
                [first.to_ascii_uppercase(), rest.to_owned()]
            })
            .collect()
    }

    pub fn text<'a>(&self, entry: &'a Yaml) -> &'a str {
        entry
            .get(self.key)
            .and_then(Yaml::text)
            .unwrap_or(self.default)
    }

    fn list(&self, entry: &Yaml) -> Vec<String> {
        let items = entry.get(self.key).map(Yaml::items).unwrap_or_default();
        items
            .iter()
            .filter_map(|item| Some(item.text()?.to_owned()))
            .collect()
    }

    /// Changes in steps with quick edit.
    pub fn is_stepped(&self) -> bool {
        matches!(
            self.kind,
            Kind::Float
                | Kind::Int
                | Kind::Bool
                | Kind::Enum(_)
                | Kind::Flags
                | Kind::Permissions
                | Kind::Item
        )
    }

    /// `Name: value`, colored like ProjectMER's object card.
    pub fn line(&self, entry: &Yaml) -> String {
        let yellow = |text: &str| format!("<color=yellow><b>{text}</b></color>");
        let text = self.text(entry);
        let value = match self.kind {
            Kind::Bool if values::boolean(text) == Some(true) => {
                "<color=green><b>TRUE</b></color>".to_owned()
            }
            Kind::Bool => "<color=red><b>FALSE</b></color>".to_owned(),
            Kind::Color => {
                let hex = values::color(text).unwrap_or(values::BAD_COLOR).map(|c| {
                    // The mapping saturates: brighter than white is a glow.
                    format!("{:02X}", (c.clamp(0.0, 1.0) * 255.0).round() as u8)
                });
                let hex = hex[..3].concat();
                format!("<color=#{hex}><b>{text}</b></color>")
            }
            Kind::Text => shortened(text),
            Kind::Loot | Kind::Chambers => yellow(&lockers::summary(entry, self.key)),
            Kind::Roles | Kind::Ids => yellow(&self.list(entry).join(" ")),
            Kind::Weights => yellow(
                &entry
                    .get(self.key)
                    .map_or(0, |items| items.entries().len())
                    .to_string(),
            ),
            Kind::Enum(_)
            | Kind::Flags
            | Kind::Permissions
            | Kind::Float
            | Kind::Int
            | Kind::Vector
            | Kind::Item => yellow(text),
        };
        format!("{}: {value}", self.name())
    }

    /// The value a step up or down leads to.
    pub fn stepped(
        &self,
        entry: &Yaml,
        up: bool,
        step: usize,
        catalog: &Catalog,
    ) -> Option<String> {
        let sign = if up { 1.0 } else { -1.0 };
        let text = self.text(entry);
        let cycle = |names: &[&str], at: Option<usize>| {
            let count = names.len();
            let next = match (at, up) {
                (_, _) if count == 0 => return None,
                (Some(at), true) => (at + 1) % count,
                (Some(at), false) => (at + count - 1) % count,
                (None, true) => 0,
                (None, false) => count - 1,
            };
            Some(names[next].to_owned())
        };
        match self.kind {
            Kind::Float => {
                let value = values::number(text)? + sign * FLOAT_STEPS[step];
                Some(format!("{}", (value * 10_000.0).round() / 10_000.0))
            }
            Kind::Int => {
                let value = text.trim().parse::<i32>().ok()?;
                Some((value + sign as i32 * INT_STEPS[step]).to_string())
            }
            Kind::Bool => Some((!values::boolean(text)?).to_string()),
            Kind::Enum(names) => {
                let value = values::enum_value(text, names);
                let names: Vec<_> = names.to_vec();
                let at = names.iter().position(|(_, v)| Some(*v) == value);
                let names: Vec<_> = names.iter().map(|(name, _)| *name).collect();
                cycle(&names, at)
            }
            Kind::Flags => cycle(&FLAGS, values::primitive_flags(text).map(usize::from)),
            Kind::Permissions => {
                let value = values::door_permissions(text).map(i32::from);
                let names = values::DOOR_PERMISSIONS;
                let at = names.iter().position(|(_, v)| Some(*v) == value);
                let names: Vec<_> = names.iter().map(|(name, _)| *name).collect();
                cycle(&names, at)
            }
            Kind::Item => {
                let names: Vec<_> = catalog.items.iter().map(String::as_str).collect();
                let at = names.iter().position(|n| n.eq_ignore_ascii_case(text));
                cycle(&names, at)
            }
            _ => None,
        }
    }

    pub fn step_text(&self, step: usize) -> String {
        match self.kind {
            Kind::Float => FLOAT_STEPS[step].to_string(),
            Kind::Int => INT_STEPS[step].to_string(),
            _ => "toggle".to_owned(),
        }
    }

    /// Sets the property from command arguments.
    pub fn set(&self, entry: &mut Yaml, args: &[&str], catalog: &Catalog) -> Result<(), String> {
        if matches!(self.kind, Kind::Roles | Kind::Ids) {
            return self.set_list(entry, args, catalog);
        }
        match self.kind {
            Kind::Loot => return lockers::set_loot(entry, args, catalog),
            Kind::Chambers => return lockers::set_chambers(entry, args, catalog),
            _ => {}
        }
        let choices = |names: &mut dyn Iterator<Item = String>| {
            let bad = args
                .first()
                .map(|a| format!("\"{a}\" is not a valid argument!"))
                .unwrap_or_default();
            let list: Vec<_> = names.map(|name| format!("\n- {name}")).collect();
            format!("{bad}\n{} values:{}", self.name(), list.concat())
        };
        let value = match self.kind {
            Kind::Enum(names) => {
                let value = args.first().and_then(|a| values::enum_value(a, names));
                let found = names.iter().find(|(_, v)| Some(*v) == value);
                let (name, _) = found
                    .ok_or_else(|| choices(&mut names.iter().map(|(n, v)| format!("{n} = {v}"))))?;
                Yaml::plain(*name)
            }
            Kind::Flags => {
                let flags = (!args.is_empty())
                    .then(|| values::primitive_flags(&args.concat()))
                    .flatten();
                let flags = flags.ok_or_else(|| {
                    choices(&mut FLAGS.iter().enumerate().map(|(v, n)| format!("{n} = {v}")))
                })?;
                Yaml::plain(FLAGS[usize::from(flags)])
            }
            Kind::Permissions => {
                let flags = values::door_permissions(&args.join(" ")).ok_or_else(|| {
                    let names = values::DOOR_PERMISSIONS.iter();
                    choices(&mut names.map(|(n, v)| format!("{n} = {v}")))
                })?;
                Yaml::plain(values::door_permissions_text(flags))
            }
            Kind::Item => {
                let item = args
                    .first()
                    .and_then(|a| catalog.items.iter().find(|i| i.eq_ignore_ascii_case(a)));
                Yaml::plain(item.ok_or_else(|| choices(&mut catalog.items.iter().cloned()))?)
            }
            Kind::Weights => {
                return Err(format!(
                    "{} can only be edited in the map file.",
                    self.name()
                ));
            }
            _ if args.is_empty() => {
                return Err(format!("You need to provide a value for {}!", self.name()));
            }
            Kind::Text => Yaml::string(args.join(" ")),
            kind => {
                let text = args.join(" ");
                let value = match kind {
                    Kind::Float => values::number(&text).map(|v| Yaml::plain(v.to_string())),
                    Kind::Int => text.parse::<i32>().ok().map(|v| Yaml::plain(v.to_string())),
                    Kind::Bool => values::boolean(&text).map(|v| Yaml::plain(v.to_string())),
                    Kind::Color => values::color(&text).map(|_| Yaml::string(&text)),
                    _ => vector(args).map(|v| Yaml::plain(vector_text(v))),
                };
                value.ok_or_else(|| {
                    format!("\"{text}\" is not a valid value for {}!", self.name())
                })?
            }
        };
        self.store(entry, value);
        Ok(())
    }

    /// Writes the property, and drops what only fit its old value.
    pub fn store(&self, entry: &mut Yaml, value: Yaml) {
        entry.set(self.key, value);
        if self.key == "locker_type" {
            lockers::OF_TYPE.iter().for_each(|key| entry.remove(key));
        }
    }

    fn set_list(&self, entry: &mut Yaml, args: &[&str], catalog: &Catalog) -> Result<(), String> {
        let (verb, names) = args
            .split_first()
            .filter(|(_, names)| !names.is_empty())
            .ok_or("Invalid arguments! Use add/remove and values.")?;
        let mut list = self.list(entry);
        for name in names {
            let known = match self.kind {
                Kind::Roles => {
                    let mut roles = catalog.roles.iter().map(|(role, _)| role);
                    roles
                        .find(|role| role.eq_ignore_ascii_case(name))
                        .ok_or_else(|| {
                            let roles: Vec<_> = catalog
                                .roles
                                .iter()
                                .map(|(role, _)| role.as_str())
                                .collect();
                            format!("\"{name}\" is not a role! Roles: {}", roles.join(", "))
                        })?
                        .clone()
                }
                _ => name.trim_start_matches('#').to_owned(),
            };
            match verb.to_ascii_lowercase().as_str() {
                "a" | "add" if list.contains(&known) => {}
                "a" | "add" => list.push(known),
                "rm" | "remove" => list.retain(|n| *n != known),
                _ => return Err("Invalid arguments! Use add/remove.".to_owned()),
            }
        }
        let quoted = |name: &String| match self.kind {
            // An id like 12345678 would read as a number.
            Kind::Ids => Yaml::string(name),
            _ => Yaml::plain(name),
        };
        entry.set(self.key, Yaml::List(list.iter().map(quoted).collect()));
        Ok(())
    }
}

pub const FLOAT_STEPS: [f32; 3] = [0.1, 1.0, 10.0];
pub const INT_STEPS: [i32; 3] = [1, 5, 10];
pub const STEP_NAMES: [&str; 3] = ["small", "medium", "large"];

/// Three numbers, or one `(x, y, z)`.
fn vector(args: &[&str]) -> Option<[f32; 3]> {
    if let [x, y, z] = args
        && let (Some(x), Some(y), Some(z)) =
            (values::number(x), values::number(y), values::number(z))
    {
        return Some([x, y, z]);
    }
    values::vector(&args.concat())
}

fn shortened(text: &str) -> String {
    let mut short: String = text.chars().take(32).collect();
    if short.len() < text.len() {
        short.push_str("...");
    }
    format!("<noparse>{short}</noparse>")
}

/// `DescribeChanges`: one line per property that differs.
pub fn changes(section: &str, from: &Yaml, to: &Yaml) -> String {
    const LINES: usize = 6;
    let transform = ["position", "rotation", "scale"].map(|key| field(key, Kind::Text, ""));
    let mut lines = Vec::new();
    for field in transform.iter().chain(&PLACE).chain(of(section)) {
        let value = |entry: &Yaml| match field.kind {
            Kind::Roles | Kind::Ids => format!("[{}]", field.list(entry).join(", ")),
            Kind::Loot | Kind::Chambers => lockers::summary(entry, field.key),
            _ => field.text(entry).to_owned(),
        };
        let (old, new) = (value(from), value(to));
        if old != new {
            lines.push(format!(
                "\n{}: <color=#8A8A8A>{}</color> -> <color=yellow>{}</color>",
                field.name(),
                shortened(&old),
                shortened(&new)
            ));
        }
    }
    let more = lines.len().saturating_sub(LINES);
    lines.truncate(LINES);
    if more > 0 {
        lines.push(format!("\n<color=#8A8A8A>+{more} more</color>"));
    }
    lines.concat()
}
