//! `mp modify loot` and `mp modify chambers`: what is in a locker and who opens it.

use crate::files::locker::{chamber_list, chambers_yaml, loot_list, loot_yaml};
use crate::files::values;
use crate::files::yaml::Yaml;
use crate::object::{Catalog, LockerChamber, LockerLoot, LockerSpec};

/// The properties that belong to one locker type; ProjectMER resets them with it.
pub const OF_TYPE: [&str; 2] = ["loot", "chambers"];

const LOOT_USAGE: &str = "Usage:\n\
    loot add <item> [chance points] [min] [max] [how many times]\n\
    loot remove <item>\n\
    loot clear / loot default";
const CHAMBER_USAGE: &str = "Usage:\n\
    chambers <number|all> permissions <names|None>\n\
    chambers <number|all> open <true|false>\n\
    chambers <number|all> items <items|any>\n\
    chambers default";

fn defaults<'a>(entry: &Yaml, catalog: &'a Catalog) -> Result<&'a LockerSpec, String> {
    let kind = match entry.get("locker_type").and_then(Yaml::text) {
        Some(text) => values::locker_type(text).ok_or("The locker has an unknown type.")?,
        None => 0,
    };
    let mut known = catalog.lockers.iter();
    known
        .find(|locker| locker.kind == kind)
        .ok_or_else(|| "This server has no data of this locker type.".to_owned())
}

fn item(name: &str, catalog: &Catalog) -> Result<String, String> {
    let mut items = catalog.items.iter();
    items
        .find(|item| item.eq_ignore_ascii_case(name))
        .cloned()
        .ok_or_else(|| {
            format!(
                "\"{name}\" is not an item! Items: {}",
                catalog.items.join(", ")
            )
        })
}

fn amounts(min: i32, max: i32) -> String {
    if max > min {
        format!("{min}-{max}")
    } else {
        min.to_string()
    }
}

fn loot_text(loot: &[LockerLoot]) -> String {
    if loot.is_empty() {
        return "\nThe locker is empty.".to_owned();
    }
    let total: i32 = loot.iter().map(|l| l.points + 1).sum();
    loot.iter()
        .map(|l| {
            let share = 100.0 * (l.points + 1) as f32 / total.max(1) as f32;
            format!(
                "\n- {} x{}, {} points ({share:.0}%), up to {} times",
                l.item,
                amounts(l.min, l.max),
                l.points,
                l.uses
            )
        })
        .collect()
}

fn chambers_text(chambers: &[LockerChamber]) -> String {
    let line = |(i, c): (usize, &LockerChamber)| {
        let items = if c.items.is_empty() {
            "any item".to_owned()
        } else {
            c.items.join(" ")
        };
        format!(
            "\n{}. {}, permissions: {}, {items}",
            i + 1,
            if c.open { "open" } else { "closed" },
            values::door_permissions_text(c.permissions)
        )
    };
    chambers.iter().enumerate().map(line).collect()
}

pub fn set_loot(entry: &mut Yaml, args: &[&str], catalog: &Catalog) -> Result<(), String> {
    let mut loot = match loot_list(entry)? {
        Some(loot) => loot,
        None => defaults(entry, catalog)?.loot.clone().unwrap_or_default(),
    };
    let verb = args.first().map(|verb| verb.to_ascii_lowercase());
    match (verb.as_deref(), &args[args.len().min(1)..]) {
        (Some("a" | "add"), [name, numbers @ ..]) if numbers.len() <= 4 => {
            let name = item(name, catalog)?;
            let number = |i: usize, default: i32| match numbers.get(i) {
                Some(text) => text
                    .parse::<i32>()
                    .ok()
                    .filter(|n| *n >= 0)
                    .ok_or_else(|| format!("\"{text}\" isn't a valid number.\n{LOOT_USAGE}")),
                None => Ok(default),
            };
            let min = number(1, 1)?;
            let new = LockerLoot::new(name, number(3, 1)?, number(0, 0)?, min, number(2, min)?);
            match loot.iter_mut().find(|l| l.item == new.item) {
                Some(old) => *old = new,
                None => loot.push(new),
            }
        }
        (Some("rm" | "remove"), [name]) => {
            let before = loot.len();
            loot.retain(|l| !l.item.eq_ignore_ascii_case(name));
            if loot.len() == before {
                return Err(format!("There is no {name} in it.{}", loot_text(&loot)));
            }
        }
        (Some("clear"), []) => loot.clear(),
        (Some("default"), []) => {
            entry.remove("loot");
            return Ok(());
        }
        _ => return Err(format!("{}\n\n{LOOT_USAGE}", loot_text(&loot))),
    }
    entry.set("loot", loot_yaml(&loot));
    Ok(())
}

pub fn set_chambers(entry: &mut Yaml, args: &[&str], catalog: &Catalog) -> Result<(), String> {
    let default = defaults(entry, catalog)?.chambers.clone();
    let default = default.unwrap_or_default();
    let mut chambers = chamber_list(entry)?.unwrap_or_default();
    // Chambers a file leaves out keep the prefab's settings.
    chambers.truncate(default.len());
    chambers.extend_from_slice(&default[chambers.len()..]);
    let usage =
        |chambers: &[LockerChamber]| Err(format!("{}\n\n{CHAMBER_USAGE}", chambers_text(chambers)));
    let [which, rest @ ..] = args else {
        return usage(&chambers);
    };
    if which.eq_ignore_ascii_case("default") {
        entry.remove("chambers");
        return Ok(());
    }
    let [what, values @ ..] = rest else {
        return usage(&chambers);
    };
    let picked = if which.eq_ignore_ascii_case("all") {
        0..chambers.len()
    } else {
        let number = which.parse::<usize>().ok();
        match number.filter(|n| (1..=chambers.len()).contains(n)) {
            Some(n) => n - 1..n,
            None => return usage(&chambers),
        }
    };
    let what = what.to_ascii_lowercase();
    match (what.as_str(), values) {
        ("open" | "isopen", [value]) => {
            let Some(open) = values::boolean(value) else {
                return usage(&chambers);
            };
            chambers[picked].iter_mut().for_each(|c| c.open = open);
        }
        ("permissions" | "requiredpermissions", [_, ..]) => {
            let permissions = values::door_permissions(&values.join(" ")).ok_or_else(|| {
                let names = values::DOOR_PERMISSIONS.iter().map(|(name, _)| *name);
                format!("Permissions: {}", names.collect::<Vec<_>>().join(", "))
            })?;
            for chamber in &mut chambers[picked] {
                chamber.permissions = permissions;
            }
        }
        ("items" | "acceptableitems", [_, ..]) => {
            let items = if values.len() == 1 && values[0].eq_ignore_ascii_case("any") {
                Vec::new()
            } else {
                let items = values.iter().map(|name| item(name, catalog));
                items.collect::<Result<Vec<_>, _>>()?
            };
            for chamber in &mut chambers[picked] {
                chamber.items.clone_from(&items);
            }
        }
        _ => return usage(&chambers),
    }
    entry.set("chambers", chambers_yaml(&chambers));
    Ok(())
}

/// A locker property in one line.
pub fn summary(entry: &Yaml, key: &str) -> String {
    const NAMES: usize = 3;
    if entry.get(key).is_none() {
        return "default".to_owned();
    }
    if key == "loot" {
        return match loot_list(entry) {
            Ok(Some(loot)) if loot.is_empty() => "empty".to_owned(),
            Ok(Some(loot)) => {
                let names = loot.iter().take(NAMES).map(|l| l.item.as_str());
                let mut text = names.collect::<Vec<_>>().join(", ");
                if loot.len() > NAMES {
                    text.push_str(&format!(" +{}", loot.len() - NAMES));
                }
                text
            }
            _ => "unreadable".to_owned(),
        };
    }
    match chamber_list(entry) {
        Ok(Some(chambers)) => {
            let open = chambers.iter().filter(|c| c.open).count();
            let mut permissions = chambers.iter().map(|c| c.permissions).collect::<Vec<_>>();
            permissions.sort_unstable();
            permissions.dedup();
            let permissions = match permissions[..] {
                [] => "None".to_owned(),
                [one] => values::door_permissions_text(one),
                _ => "mixed".to_owned(),
            };
            format!("{} ({open} open), {permissions}", chambers.len())
        }
        _ => "unreadable".to_owned(),
    }
}
