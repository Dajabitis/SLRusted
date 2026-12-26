//! ProjectMER maps: `<name>.yml`, sections of named objects anchored to rooms.

use crate::files::locker;
use crate::files::values;
use crate::files::yaml::Yaml;
use crate::math::Vec3;
use crate::object::placed::PlacedKind;
use crate::object::{
    Content, DoorSpec, ElevatorSpec, GeneratorSpec, LockerSpec, TEXT_SIZE, TeslaSpec, target,
};

/// The sections this server spawns, in ProjectMER's spawn order.
pub const SECTIONS: [&str; 20] = [
    "primitives",
    "lights",
    "doors",
    "workstations",
    "item_spawnpoints",
    "player_spawnpoints",
    "capybaras",
    "texts",
    "interactables",
    "scp079_cameras",
    "shooting_targets",
    "lockers",
    "waypoints",
    "player_blockers",
    "generators",
    "tesla_gates",
    "elevators",
    PREFABS,
    "schematics",
    "teleports",
];

/// One section for what ProjectMER splits into [`SPLIT_PREFABS`].
const PREFABS: &str = "prefabs";

/// ProjectMER's sections, their type property with its default, and where their numbers start in
/// [`values::PREFAB_TYPES`].
const SPLIT_PREFABS: [(&str, &str, &str, i32); 2] = [
    ("mirror_prefabs", "mirror_type", "BrokenElectricalBox", 0),
    (
        "game_prefabs",
        "prefab_type",
        "BarbedWire",
        values::FIRST_GAME_PREFAB,
    ),
];

/// The section and default properties of an object type `mp create` accepts.
pub const CREATABLE: [(&str, &str); 19] = [
    ("Primitive", "primitives"),
    ("Light", "lights"),
    ("Door", "doors"),
    ("Workstation", "workstations"),
    ("ItemSpawnpoint", "item_spawnpoints"),
    ("PlayerSpawnpoint", "player_spawnpoints"),
    ("Capybara", "capybaras"),
    ("Text", "texts"),
    ("ShootingTarget", "shooting_targets"),
    ("Locker", "lockers"),
    ("Teleport", "teleports"),
    ("Interactable", "interactables"),
    ("Waypoint", "waypoints"),
    ("Scp079Camera", "scp079_cameras"),
    ("PlayerBlocker", "player_blockers"),
    ("Generator", "generators"),
    ("TeslaGate", "tesla_gates"),
    ("Elevator", "elevators"),
    ("Prefab", PREFABS),
];

/// Where an object goes in every room it matches.
#[derive(Clone, Debug, PartialEq)]
pub struct Anchor {
    /// `Zone_Shape_Name`.
    pub room: String,
    /// Which of the matching rooms, or negative for all of them.
    pub index: i32,
    pub position: Vec3,
    pub rotation: Vec3,
    pub scale: Vec3,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    Object(Content),
    /// Each of `count` pickups rolls `chance` and picks one of the weighted `items`.
    Items {
        items: Vec<(String, f32)>,
        count: u32,
        chance: f32,
        radius: f32,
        locked: bool,
    },
    Schematic(String),
    /// Where players of `roles` spawn.
    PlayerSpawn {
        roles: Vec<String>,
    },
    /// A box the size of the object that sends players to one of `targets`.
    Teleport {
        targets: Vec<String>,
        cooldown: f32,
    },
}

/// More pickups than this from one spawnpoint is a typo, not a map.
const MAX_ITEMS: u32 = 200;

/// Moves the objects of ProjectMER's two prefab sections into ours.
pub fn join_prefabs(data: &mut Yaml) {
    for (section, key, default, first) in SPLIT_PREFABS {
        let old = data.get(section).map(Yaml::entries).unwrap_or_default();
        if old.is_empty() {
            continue;
        }
        let mut moved = old.to_vec();
        data.remove(section);
        for (_, entry) in &mut moved {
            let kind = entry.get(key).and_then(Yaml::text).unwrap_or(default);
            let kind = match kind.trim().parse::<i32>() {
                Ok(number) => number.saturating_add(first).to_string(),
                Err(_) => kind.to_owned(),
            };
            entry.remove(key);
            entry.set("prefab_type", Yaml::plain(kind));
        }
        let ours = data.section_mut(PREFABS);
        for (id, entry) in moved {
            let taken = |id: &str| ours.iter().any(|(key, _)| key == id);
            let free = (2..).map(|copy| format!("{id}_{copy}"));
            let id = std::iter::once(id.clone())
                .chain(free)
                .find(|id| !taken(id));
            ours.extend(id.map(|id| (id, entry)));
        }
    }
}

/// Reads one object of a section in [`SECTIONS`]. Missing properties take ProjectMER's
/// defaults; unreadable ones are errors.
pub fn object(section: &str, entry: &Yaml) -> Result<(Anchor, Body), String> {
    let text = |key: &str| {
        entry
            .get(key)
            .and_then(Yaml::text)
            .filter(|text| !text.is_empty())
    };
    macro_rules! read {
        ($key:expr, $parse:expr, $default:expr) => {
            match text($key) {
                Some(value) => $parse(value).ok_or_else(|| format!("bad {} \"{value}\"", $key))?,
                None => $default,
            }
        };
    }
    let choice =
        |names: &'static [(&'static str, i32)]| move |value: &str| values::enum_value(value, names);
    let anchor = Anchor {
        room: text("room").unwrap_or("Unknown").to_owned(),
        index: read!("index", |v: &str| v.parse().ok(), -1),
        position: read!("position", values::vector, [0.0; 3]),
        rotation: read!("rotation", values::vector, [0.0; 3]),
        scale: read!("scale", values::vector, [1.0; 3]),
    };
    let kind = match section {
        "primitives" => PlacedKind::Primitive {
            shape: read!("primitive_type", choice(values::PRIMITIVE_TYPES), 3),
            color: read!("color", values::color, [1.0, 0.0, 0.0, 1.0]),
            flags: read!("primitive_flags", values::primitive_flags, 3),
        },
        "player_blockers" => PlacedKind::Blocker {
            shape: read!("primitive_type", choice(values::PRIMITIVE_TYPES), 3),
            items_allowed: read!("items_allowed", values::boolean, true),
            bullets_allowed: read!("bullets_allowed", values::boolean, true),
            roles: list(entry, "roles"),
        },
        "lights" => PlacedKind::Light {
            color: read!("color", values::color, [1.0; 4]),
            intensity: read!("intensity", values::number, 1.0),
            range: read!("range", values::number, 1.0),
            shadow_type: read!("shadows", choice(values::LIGHT_SHADOWS), 1),
            shadow_strength: read!("strength", values::number, 0.0),
            light_type: read!("light_type", choice(values::LIGHT_TYPES), 2),
            shape: read!("shape", choice(values::LIGHT_SHAPES), 0),
            spot_angle: read!("spot_angle", values::number, 30.0),
            inner_spot_angle: read!("inner_spot_angle", values::number, 0.0),
        },
        "texts" => {
            let size = read!(
                "display_size",
                values::vector,
                [TEXT_SIZE[0], TEXT_SIZE[1], 0.0]
            );
            PlacedKind::Text {
                format: text("text").unwrap_or("Custom Text").to_owned(),
                display_size: [size[0], size[1]],
            }
        }
        "interactables" => PlacedKind::Interactable {
            shape: read!("collider_shape", choice(values::COLLIDER_SHAPES), 0),
            duration: read!("interaction_duration", values::number, 0.0),
            locked: read!("is_locked", values::boolean, false),
        },
        "capybaras" => PlacedKind::Capybara { collisions: true },
        "shooting_targets" => target(read!("target_type", choice(values::TARGET_TYPES), 1)),
        "scp079_cameras" => PlacedKind::Camera {
            variant: read!("camera_type", choice(values::CAMERA_TYPES), 0),
            label: text("label").unwrap_or("CustomCamera").to_owned(),
        },
        "waypoints" => PlacedKind::Waypoint {
            priority: 0.0,
            visualize: true,
        },
        "doors" => {
            let door = DoorSpec {
                kind: read!("door_type", values::door_type, 0),
                open: read!("is_open", values::boolean, false),
                locked: read!("is_locked", values::boolean, false),
                permissions: read!("required_permissions", values::door_permissions, 0),
                require_all: read!("require_all", values::boolean, true),
            };
            return Ok((anchor, Body::Object(Content::Door(door))));
        }
        "workstations" => {
            let interactable = read!("is_interactable", values::boolean, true);
            let content = Content::Workstation { interactable };
            return Ok((anchor, Body::Object(content)));
        }
        "lockers" => {
            let locker = LockerSpec {
                kind: read!("locker_type", values::locker_type, 0),
                loot: locker::loot_list(entry)?,
                chambers: locker::chamber_list(entry)?,
            };
            return Ok((anchor, Body::Object(Content::Locker(locker))));
        }
        PREFABS => {
            let kind = read!("prefab_type", choice(values::PREFAB_TYPES), 1);
            return Ok((anchor, Body::Object(Content::Prefab(kind))));
        }
        "tesla_gates" => {
            let default = TeslaSpec::default();
            let tesla = TeslaSpec {
                trigger_range: read!("trigger_range", values::number, default.trigger_range),
                idle_range: read!("idle_range", values::number, default.idle_range),
                windup_time: read!("windup_time", values::number, default.windup_time),
                cooldown_time: read!("cooldown_time", values::number, default.cooldown_time),
            };
            return Ok((anchor, Body::Object(Content::Tesla(tesla))));
        }
        "elevators" => {
            let default = ElevatorSpec::default();
            let elevator = ElevatorSpec {
                top_offset: read!("top_offset", values::vector, default.top_offset),
                travel_time: read!("travel_time", values::number, default.travel_time),
                door: read!("door_type", values::door_type, default.door),
            };
            return Ok((anchor, Body::Object(Content::Elevator(elevator))));
        }
        "generators" => {
            let default = GeneratorSpec::default();
            let generator = GeneratorSpec {
                activation_time: read!(
                    "total_activation_time",
                    values::number,
                    default.activation_time
                ),
                deactivation_time: read!(
                    "total_deactivation_time",
                    values::number,
                    default.deactivation_time
                ),
                open: read!("is_open", values::boolean, false),
                unlocked: read!("is_unlocked", values::boolean, false),
                engaged: read!("engaged", values::boolean, false),
                activating: read!("activating", values::boolean, false),
                permissions: read!(
                    "required_permissions",
                    values::door_permissions,
                    default.permissions
                ),
            };
            return Ok((anchor, Body::Object(Content::Generator(generator))));
        }
        "item_spawnpoints" => {
            let mut items = Vec::new();
            for (item, weight) in entry.get("items").map(Yaml::entries).unwrap_or_default() {
                let weight = weight
                    .text()
                    .and_then(values::number)
                    .ok_or_else(|| format!("bad weight of {item}"))?;
                if weight > 0.0 {
                    items.push((item.clone(), weight));
                }
            }
            if items.is_empty() {
                items.push((text("item_type").unwrap_or("Lantern").to_owned(), 1.0));
            }
            let body = Body::Items {
                items,
                count: read!("number_of_items", |v: &str| v.parse().ok(), 1u32).min(MAX_ITEMS),
                chance: read!("chance", values::number, 100.0),
                radius: read!("spawn_radius", values::number, 0.0),
                locked: !read!("can_be_picked_up", values::boolean, true),
            };
            return Ok((anchor, body));
        }
        "schematics" => {
            let name = text("schematic_name").ok_or("no schematic_name")?;
            return Ok((anchor, Body::Schematic(name.to_owned())));
        }
        "player_spawnpoints" => {
            let roles = list(entry, "roles");
            return Ok((anchor, Body::PlayerSpawn { roles }));
        }
        "teleports" => {
            let body = Body::Teleport {
                targets: list(entry, "targets"),
                cooldown: read!("cooldown", values::number, 5.0),
            };
            return Ok((anchor, body));
        }
        other => return Err(format!("unsupported section {other}")),
    };
    Ok((anchor, Body::Object(Content::Toy(kind))))
}

fn list(entry: &Yaml, key: &str) -> Vec<String> {
    let items = entry.get(key).map(Yaml::items).unwrap_or_default();
    items
        .iter()
        .filter_map(|item| Some(item.text()?.to_owned()))
        .collect()
}

/// `Vector3.ToString("F3")`.
pub fn vector_text([x, y, z]: Vec3) -> String {
    format!("({x:.3}, {y:.3}, {z:.3})").replace("-0.000", "0.000")
}

/// The entry `mp create` adds to a map.
pub fn new_entry(anchor: &Anchor, schematic: Option<&str>) -> Yaml {
    let vector = |v: Vec3| Yaml::plain(vector_text(v));
    let mut entry = vec![
        ("position".to_owned(), vector(anchor.position)),
        ("rotation".to_owned(), vector(anchor.rotation)),
        ("scale".to_owned(), vector(anchor.scale)),
        ("room".to_owned(), Yaml::plain(&anchor.room)),
        ("index".to_owned(), Yaml::plain(anchor.index.to_string())),
    ];
    if let Some(name) = schematic {
        entry.insert(0, ("schematic_name".to_owned(), Yaml::string(name)));
    }
    Yaml::Map(entry)
}

/// The section and properties of a schematic's block as an object of its own, for what
/// `backward_compatibility` separates from schematics.
pub fn separate(content: &Content) -> Option<(&'static str, Vec<(&'static str, Yaml)>)> {
    let name = |names: &[(&'static str, i32)], value: i32| {
        let found = names.iter().find(|(_, v)| *v == value);
        found.map_or_else(|| Yaml::plain(value.to_string()), |(n, _)| Yaml::plain(*n))
    };
    let flag = |value: bool| Yaml::plain(value.to_string());
    let target = |kind| {
        let fields = vec![("target_type", name(values::TARGET_TYPES, kind))];
        Some(("shooting_targets", fields))
    };
    match content {
        Content::Door(door) => {
            let permissions = values::door_permissions_text(door.permissions);
            let fields = vec![
                ("door_type", name(values::DOOR_TYPES, door.kind)),
                ("is_open", flag(door.open)),
                ("is_locked", flag(door.locked)),
                ("required_permissions", Yaml::plain(permissions)),
                ("require_all", flag(door.require_all)),
            ];
            Some(("doors", fields))
        }
        Content::Workstation { interactable } => Some((
            "workstations",
            vec![("is_interactable", flag(*interactable))],
        )),
        Content::Locker(spec) => {
            let mut fields = vec![("locker_type", name(values::LOCKER_TYPES, spec.kind))];
            if let Some(loot) = &spec.loot {
                fields.push(("loot", locker::loot_yaml(loot)));
            }
            if let Some(chambers) = &spec.chambers {
                fields.push(("chambers", locker::chambers_yaml(chambers)));
            }
            Some(("lockers", fields))
        }
        Content::Tesla(_) => Some(("tesla_gates", Vec::new())),
        Content::Prefab(kind) => Some((
            PREFABS,
            vec![("prefab_type", name(values::PREFAB_TYPES, *kind))],
        )),
        Content::Toy(PlacedKind::Camera { variant, label }) => {
            let fields = vec![
                ("camera_type", name(values::CAMERA_TYPES, *variant)),
                ("label", Yaml::string(label)),
            ];
            Some(("scp079_cameras", fields))
        }
        Content::Toy(PlacedKind::Capybara { .. }) => Some(("capybaras", Vec::new())),
        Content::Toy(PlacedKind::SportTarget) => target(0),
        Content::Toy(PlacedKind::DboyTarget) => target(1),
        Content::Toy(PlacedKind::BinaryTarget) => target(2),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projectmer_prefab_sections_become_one() {
        let mut data = Yaml::parse(
            "mirror_prefabs:\n  a:\n    mirror_type: PipesLong\n  b:\n    index: 1\n\
             game_prefabs:\n  a:\n    prefab_type: 3\n  c:\n    prefab_type: Airlock\n  d:\n    index: 0\n",
        )
        .unwrap();
        join_prefabs(&mut data);
        assert!(data.get("mirror_prefabs").is_none() && data.get("game_prefabs").is_none());
        let kinds: Vec<_> = data
            .get("prefabs")
            .unwrap()
            .entries()
            .iter()
            .map(|(id, entry)| match object("prefabs", entry).unwrap().1 {
                Body::Object(Content::Prefab(kind)) => (id.as_str(), kind),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            kinds,
            [("a", 7), ("b", 0), ("a_2", 11), ("c", 17), ("d", 9)]
        );
    }

    #[test]
    fn objects_read_their_properties_and_defaults() {
        let entry = Yaml::parse(
            "primitive_type: Sphere\ncolor: '#00FF00'\nprimitive_flags: Visible\n\
             position: (1.0, 2.0, 3.0)\nroom: LightContainment_Curve_Unnamed\nindex: 2\n",
        )
        .unwrap();
        let (anchor, body) = object("primitives", &entry).unwrap();
        assert_eq!(anchor.position, [1.0, 2.0, 3.0]);
        assert_eq!((anchor.scale, anchor.index), ([1.0; 3], 2));
        assert_eq!(
            body,
            Body::Object(Content::Toy(PlacedKind::Primitive {
                shape: 0,
                color: [0.0, 1.0, 0.0, 1.0],
                flags: 2
            }))
        );
        for (_, section) in CREATABLE {
            assert!(SECTIONS.contains(&section));
            object(section, &Yaml::default()).unwrap();
        }
        assert!(object("schematics", &Yaml::default()).is_err());
        let bad = Yaml::parse("position: (1, x, 2)\n").unwrap();
        assert!(object("texts", &bad).unwrap_err().contains("position"));
    }

    #[test]
    fn doors_read_types_locks_and_permissions() {
        let entry = Yaml::parse(
            "door_type: HeavyBulkDoor\nis_open: true\nis_locked: true\n\
             required_permissions: Checkpoints, ArmoryLevelOne\nrequire_all: false\n",
        )
        .unwrap();
        let door = |entry: &Yaml| match object("doors", entry).unwrap().1 {
            Body::Object(Content::Door(door)) => door,
            other => panic!("{other:?}"),
        };
        let read = door(&entry);
        assert_eq!((read.kind, read.open, read.locked), (3, true, true));
        assert_eq!((read.permissions, read.require_all), (129, false));
        assert_eq!(
            values::door_permissions_text(129),
            "Checkpoints, ArmoryLevelOne"
        );
        let plain = door(&Yaml::default());
        assert_eq!(
            (plain.kind, plain.permissions, plain.require_all),
            (0, 0, true)
        );
        for bad in [
            "door_type: Barn",
            "required_permissions: Cheese",
            "required_permissions: 4096",
        ] {
            assert!(
                object("doors", &Yaml::parse(bad).unwrap()).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn cameras_generators_and_tesla_gates_read_their_properties() {
        let content = |section: &str, text: &str| match object(section, &Yaml::parse(text).unwrap())
        {
            Ok((_, Body::Object(content))) => content,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            content("scp079_cameras", "camera_type: EzArm\nlabel: Vault\n"),
            Content::Toy(PlacedKind::Camera {
                variant: 3,
                label: "Vault".into()
            })
        );
        assert_eq!(
            content(
                "generators",
                "total_activation_time: 30\nis_unlocked: true\nrequired_permissions: None\n"
            ),
            Content::Generator(GeneratorSpec {
                activation_time: 30.0,
                unlocked: true,
                permissions: 0,
                ..GeneratorSpec::default()
            })
        );
        assert_eq!(
            content(
                "elevators",
                "top_offset: (0, 4.5, 2)\ntravel_time: 3\ndoor_type: Ez\n"
            ),
            Content::Elevator(ElevatorSpec {
                top_offset: [0.0, 4.5, 2.0],
                travel_time: 3.0,
                door: 2,
            })
        );
        assert_eq!(
            content("tesla_gates", "trigger_range: 2.5\n"),
            Content::Tesla(TeslaSpec {
                trigger_range: 2.5,
                ..TeslaSpec::default()
            })
        );
    }

    #[test]
    fn item_spawnpoints_read_weights_and_locks() {
        let entry = Yaml::parse(
            "items:\n  Medkit: 3\n  Radio: 0\nnumber_of_items: 99999\ncan_be_picked_up: false\n",
        )
        .unwrap();
        let (_, body) = object("item_spawnpoints", &entry).unwrap();
        let Body::Items {
            items,
            count,
            locked,
            ..
        } = body
        else {
            panic!("items")
        };
        assert_eq!(items, [("Medkit".to_owned(), 3.0)]);
        assert_eq!((count, locked), (MAX_ITEMS, true));
    }

    #[test]
    fn a_created_entry_reads_back() {
        let anchor = Anchor {
            room: "Surface_Undefined_Outside".into(),
            index: 0,
            position: [1.25, 0.0, -3.5],
            rotation: [0.0, 90.0, 0.0],
            scale: [1.0; 3],
        };
        let entry = new_entry(&anchor, Some("123"));
        let read = object("schematics", &Yaml::parse(&entry.emit()).unwrap()).unwrap();
        assert_eq!(read, (anchor, Body::Schematic("123".into())));
    }
}
