//! Property conversions shared by schematics (JSON) and maps (YAML).

use crate::math::Vec3;

pub const PRIMITIVE_TYPES: &[(&str, i32)] = &[
    ("Sphere", 0),
    ("Capsule", 1),
    ("Cylinder", 2),
    ("Cube", 3),
    ("Plane", 4),
    ("Quad", 5),
    ("Cone", 6),
    ("Triangle", 7),
    ("TriangleSolid", 8),
    ("Triangle90", 9),
    ("Triangle90Solid", 10),
];
pub const COLLIDER_SHAPES: &[(&str, i32)] = &[("Box", 0), ("Sphere", 1), ("Capsule", 2)];
pub const LIGHT_SHADOWS: &[(&str, i32)] = &[("None", 0), ("Hard", 1), ("Soft", 2)];
pub const LIGHT_TYPES: &[(&str, i32)] = &[
    ("Spot", 0),
    ("Directional", 1),
    ("Point", 2),
    ("Area", 3),
    ("Rectangle", 3),
    ("Disc", 4),
    ("Pyramid", 5),
    ("Box", 6),
    ("Tube", 7),
];
pub const LIGHT_SHAPES: &[(&str, i32)] = &[("Cone", 0), ("Pyramid", 1), ("Box", 2)];
/// ProjectMER's `TargetType`.
pub const TARGET_TYPES: &[(&str, i32)] = &[("Sport", 0), ("ClassD", 1), ("Binary", 2)];

/// `TriggerTargetType`.
pub const TRIGGER_TARGETS: &[(&str, i32)] = &[("None", 0), ("Player", 1), ("Trigger", 2)];

/// ProjectMER's `CameraType`.
pub const CAMERA_TYPES: &[(&str, i32)] =
    &[("Lcz", 0), ("Hcz", 1), ("Ez", 2), ("EzArm", 3), ("Sz", 4)];

/// ProjectMER's `LockerType`, with its spelling.
pub const LOCKER_TYPES: &[(&str, i32)] = &[
    ("PedestalScp500", 0),
    ("LargeGun", 1),
    ("RifleRack", 2),
    ("Misc", 3),
    ("Medkit", 4),
    ("Adrenaline", 5),
    ("PedestalScp018", 6),
    ("PedestalScp207", 7),
    ("PedestalScp244", 8),
    ("PedestalScp268", 9),
    ("PedestalScp1853", 10),
    ("PedestalScp2176", 11),
    ("PedestalScpScp1576", 12),
    ("PedestalAntiScp207", 13),
    ("PedestalScp1344", 14),
    ("ExperimentalWeapon", 15),
    ("PedestalScp1509", 16),
];

/// ProjectMER's `MirrorPrefabType`, then its `GamePrefabType` from [`FIRST_GAME_PREFAB`].
pub const PREFAB_TYPES: &[(&str, i32)] = &[
    ("BrokenElectricalBox", 0),
    ("SimpleBoxes", 1),
    ("PipesShort", 2),
    ("BoxesLadder", 3),
    ("TankSupportedShelf", 4),
    ("AngledFences", 5),
    ("HugeOrangePipes", 6),
    ("PipesLong", 7),
    ("EmergencyGenerator", 8),
    ("BarbedWire", 9),
    ("MetalGate", 10),
    ("Sinkhole", 11),
    ("Tantrum", 12),
    ("TantrumBrownCandy", 13),
    ("AmnesticCloud", 14),
    ("CheckpointGate", 15),
    ("CheckpointSingle", 16),
    ("Airlock", 17),
    ("LandlinePhone", 18),
    ("BlastDoor", 19),
    ("Door914", 20),
    ("PersonnelLockerEngineer", 21),
    ("PersonnelLockerFacilityGuard", 22),
    ("PersonnelLockerOfficeWorker", 23),
    ("PersonnelLockerScientist", 24),
    ("PersonnelLockerVacant", 25),
];
pub const FIRST_GAME_PREFAB: i32 = 8;

/// ProjectMER's `DoorType`, each value once.
pub const DOOR_TYPES: &[(&str, i32)] = &[
    ("Lcz", 0),
    ("Hcz", 1),
    ("Ez", 2),
    ("Bulkdoor", 3),
    ("Gate", 4),
    ("SzExteriorDouble", 5),
    ("SzExteriorSingle", 6),
    ("SzInteriorSingle", 7),
    ("GarageWhite", 8),
    ("GarageWhiteTall", 9),
    ("GarageYellow", 10),
    ("Prison", 11),
];
/// Its second names.
const DOOR_ALIASES: &[(&str, i32)] = &[
    ("LightContainmentDoor", 0),
    ("HeavyContainmentDoor", 1),
    ("EntranceDoor", 2),
    ("HeavyBulkDoor", 3),
];
/// `DoorPermissionFlags`.
pub const DOOR_PERMISSIONS: &[(&str, i32)] = &[
    ("None", 0),
    ("Checkpoints", 1),
    ("ExitGates", 2),
    ("Intercom", 4),
    ("AlphaWarhead", 8),
    ("ContainmentLevelOne", 16),
    ("ContainmentLevelTwo", 32),
    ("ContainmentLevelThree", 64),
    ("ArmoryLevelOne", 128),
    ("ArmoryLevelTwo", 256),
    ("ArmoryLevelThree", 512),
    ("ScpOverride", 1024),
    ("All", 2047),
];

/// `Color.magenta * 3`, what ProjectMER shows for an unreadable color.
pub const BAD_COLOR: [f32; 4] = [3.0, 0.0, 3.0, 3.0];

/// `Enum.Parse` ignoring case, or the number itself.
pub fn enum_value(text: &str, names: &[(&str, i32)]) -> Option<i32> {
    let text = text.trim();
    if let Ok(value) = text.parse::<i32>() {
        return names.iter().any(|(_, v)| *v == value).then_some(value);
    }
    names
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(text))
        .map(|(_, v)| *v)
}

/// `PrimitiveFlags`: a number or a comma-separated list of names.
pub fn primitive_flags(text: &str) -> Option<u8> {
    if let Ok(value) = text.trim().parse::<u8>() {
        return (value <= 3).then_some(value);
    }
    text.split(',').try_fold(0, |flags, name| {
        Some(flags | enum_value(name, &[("None", 0), ("Collidable", 1), ("Visible", 2)])? as u8)
    })
}

pub fn locker_type(text: &str) -> Option<i32> {
    enum_value(text, LOCKER_TYPES).or_else(|| enum_value(text, &[("PedestalScp1576", 12)]))
}

pub fn door_type(text: &str) -> Option<i32> {
    enum_value(text, DOOR_TYPES).or_else(|| enum_value(text, DOOR_ALIASES))
}

/// `DoorPermissionFlags`: a number or names separated by commas or spaces.
pub fn door_permissions(text: &str) -> Option<u16> {
    if let Ok(value) = text.trim().parse::<u16>() {
        return (value <= 2047).then_some(value);
    }
    let mut names = text
        .split([',', ' '])
        .filter(|name| !name.is_empty())
        .peekable();
    names.peek()?;
    names.try_fold(0, |flags, name| {
        let (_, value) = DOOR_PERMISSIONS
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(name))?;
        Some(flags | *value as u16)
    })
}

/// `DoorPermissionFlags.ToString`.
pub fn door_permissions_text(flags: u16) -> String {
    let whole = DOOR_PERMISSIONS
        .iter()
        .find(|(_, value)| *value == i32::from(flags));
    if let Some((name, _)) = whole {
        return (*name).to_owned();
    }
    let names: Vec<_> = DOOR_PERMISSIONS
        .iter()
        .filter(|(_, value)| value.count_ones() == 1 && i32::from(flags) & value != 0)
        .map(|(name, _)| *name)
        .collect();
    names.join(", ")
}

pub fn number(text: &str) -> Option<f32> {
    text.trim().parse::<f32>().ok().filter(|v| v.is_finite())
}

pub fn boolean(text: &str) -> Option<bool> {
    match text.trim() {
        t if t.eq_ignore_ascii_case("true") => Some(true),
        t if t.eq_ignore_ascii_case("false") => Some(false),
        t => t.parse::<f32>().ok().map(|v| v != 0.0),
    }
}

/// `(x, y, z)`, as `Vector3.ToString` writes it.
pub fn vector(text: &str) -> Option<Vec3> {
    let text = text.trim().trim_start_matches('(').trim_end_matches(')');
    let mut parts = text.split(',').map(number);
    let v = [parts.next()??, parts.next()??, parts.next()??];
    Some(v)
}

/// `GetColorFromString`: `r:g:b:a` with the first three out of 255 (above that glows), or hex
/// with or without `#`.
pub fn color(text: &str) -> Option<[f32; 4]> {
    let text = text.trim();
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() >= 4 {
        let part = |i: usize| number(&parts[i].replace(',', "."));
        return Some([
            part(0)? / 255.0,
            part(1)? / 255.0,
            part(2)? / 255.0,
            part(3)?,
        ]);
    }
    if text.starts_with('#') {
        return parse_html_color(text);
    }
    if text.len() == 8
        && let Some(color) = parse_html_color(&format!("#{text}"))
    {
        return Some(color);
    }
    named_color(text)
}

/// The color names `ColorUtility.TryParseHtmlString` knows.
fn named_color(text: &str) -> Option<[f32; 4]> {
    let hex = match text.to_ascii_lowercase().as_str() {
        "red" => "#ff0000",
        "cyan" | "aqua" => "#00ffff",
        "blue" => "#0000ff",
        "darkblue" => "#0000a0",
        "lightblue" => "#add8e6",
        "purple" => "#800080",
        "yellow" => "#ffff00",
        "lime" => "#00ff00",
        "fuchsia" | "magenta" => "#ff00ff",
        "white" => "#ffffff",
        "silver" => "#c0c0c0",
        "grey" => "#808080",
        "black" => "#000000",
        "orange" => "#ffa500",
        "brown" => "#a52a2a",
        "maroon" => "#800000",
        "green" => "#008000",
        "olive" => "#808000",
        "navy" => "#000080",
        "teal" => "#008080",
        _ => return None,
    };
    parse_html_color(hex)
}

/// `ColorUtility.TryParseHtmlString` for the `#RGB`, `#RGBA`, `#RRGGBB` and `#RRGGBBAA`
/// forms; named colours are not ported.
pub fn parse_html_color(text: &str) -> Option<[f32; 4]> {
    let hex = text.trim().strip_prefix('#')?;
    let digit = |c: char| c.to_digit(16).map(|d| d as f32 / 15.0);
    let byte = |a: char, b: char| {
        let hi = a.to_digit(16)?;
        let lo = b.to_digit(16)?;
        Some((hi * 16 + lo) as f32 / 255.0)
    };
    let chars: Vec<char> = hex.chars().collect();
    match chars.len() {
        3 => Some([digit(chars[0])?, digit(chars[1])?, digit(chars[2])?, 1.0]),
        4 => Some([
            digit(chars[0])?,
            digit(chars[1])?,
            digit(chars[2])?,
            digit(chars[3])?,
        ]),
        6 => Some([
            byte(chars[0], chars[1])?,
            byte(chars[2], chars[3])?,
            byte(chars[4], chars[5])?,
            1.0,
        ]),
        8 => Some([
            byte(chars[0], chars[1])?,
            byte(chars[2], chars[3])?,
            byte(chars[4], chars[5])?,
            byte(chars[6], chars[7])?,
        ]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_vectors_and_flags() {
        assert_eq!(color("#ff000080").unwrap()[3], 128.0 / 255.0);
        assert_eq!(color("FF0000FF"), Some([1.0, 0.0, 0.0, 1.0]));
        assert_eq!(color("510:0:255:0.5"), Some([2.0, 0.0, 1.0, 0.5]));
        assert_eq!(color("white"), Some([1.0; 4]));
        assert_eq!(color("nope"), None);
        assert_eq!(vector("(1.5, -2, 3)"), Some([1.5, -2.0, 3.0]));
        assert_eq!(vector("(1, 2)"), None);
        assert_eq!(vector("(1, NaN, 2)"), None);
        assert_eq!(primitive_flags("Collidable, Visible"), Some(3));
        assert_eq!(primitive_flags("2"), Some(2));
        assert_eq!(primitive_flags("9"), None);
        assert_eq!(enum_value("quad", PRIMITIVE_TYPES), Some(5));
        assert_eq!(enum_value("Triangle90", PRIMITIVE_TYPES), Some(9));
    }
}
