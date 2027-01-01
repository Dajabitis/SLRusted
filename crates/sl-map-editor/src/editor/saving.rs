//! Writing maps to files: saving, merging, comparing and importing models.

use std::collections::{BTreeMap, HashSet};

use super::rooms::frames;
use super::{MapEditor, UNTITLED, clutter_seed, fields, merge};
use crate::files::library::checked;
use crate::files::map::{self, Body};
use crate::files::obj;
use crate::files::yaml::Yaml;
use crate::math::{conjugate, euler_angles, multiply};

/// The options after the file of `mp objimport`, and whether to overwrite.
fn mesh_options(args: &[&str]) -> Result<(obj::Options, bool), String> {
    let mut options = obj::Options {
        scale: 1.0,
        flip: true,
        solid: false,
    };
    let mut overwrite = false;
    for arg in args {
        match arg.to_ascii_lowercase().as_str() {
            "solid" => options.solid = true,
            "noflip" => options.flip = false,
            "overwrite" => overwrite = true,
            text => {
                options.scale = text
                    .replace(',', ".")
                    .parse()
                    .ok()
                    .filter(|scale| (0.0001..=10_000.0).contains(scale))
                    .ok_or_else(|| format!("\"{arg}\" isn't a valid scale or option."))?;
            }
        }
    }
    Ok((options, overwrite))
}

impl MapEditor {
    /// Merges the untitled map into `name`, writes it and loads the result.
    pub fn save(&mut self, name: &str) -> Result<String, String> {
        checked(name)?;
        if name.eq_ignore_ascii_case(UNTITLED) {
            return Err("This map name is reserved for internal use!".to_owned());
        }
        if self.config.backward_compatibility {
            self.separate_blocks(name);
        }
        let data = self.merged(name)?;
        self.library.write_map(name, &data)?;
        self.unload(UNTITLED);
        self.rename_history(UNTITLED, name, None);
        self.load(name)?;
        Ok(format!("Map named {name} has been successfully saved!"))
    }

    /// `MapUtils.SaveMap` with `BackwardCompatibility`: blocks of new schematics that the
    /// original plugin cannot have there become objects with the block's name.
    fn separate_blocks(&mut self, target: &str) {
        let Some(schematics) = self
            .maps
            .get(UNTITLED)
            .and_then(|map| map.data.get("schematics"))
            .cloned()
        else {
            return;
        };
        let saved = self.library.read_map(target).unwrap_or_default();
        let mut taken: HashSet<String> = saved
            .entries()
            .iter()
            .chain(self.maps.values().flat_map(|map| map.data.entries()))
            .flat_map(|(_, objects)| objects.entries())
            .map(|(id, _)| id.clone())
            .collect();
        for (schematic_id, entry) in schematics.entries() {
            let Ok((anchor, Body::Schematic(name))) = map::object("schematics", entry) else {
                continue;
            };
            let Ok(schematic) = self.library.read_schematic(&name) else {
                continue;
            };
            let Some(room) = frames(&anchor, &self.rooms).into_iter().next() else {
                continue;
            };
            let mut blocks = Vec::new();
            let seed = self.maps.get(UNTITLED).and_then(|map| {
                let live = map.live.iter().find(|live| live.id == *schematic_id);
                live.map(|live| live.seed)
            });
            let seed = seed.unwrap_or_default();
            schematic.place(
                room.child(anchor.position, anchor.rotation, anchor.scale),
                clutter_seed(seed, 0),
                |visit| {
                    let block = visit.placement.map(|p| (visit.name.to_owned(), p));
                    blocks.extend(block);
                },
                &mut BTreeMap::new(),
            );
            for (name, block) in blocks {
                let Some((section, fields)) = map::separate(&block.content) else {
                    continue;
                };
                let turn = multiply(conjugate(room.rotation), block.rotation);
                let anchor = map::Anchor {
                    room: anchor.room.clone(),
                    index: anchor.index,
                    position: room.inverse_point_unscaled(block.position),
                    rotation: euler_angles(turn),
                    scale: block.scale,
                };
                let mut object = map::new_entry(&anchor, None);
                for (key, value) in fields {
                    object.set(key, value);
                }
                let mut id = name.clone();
                let mut copy = 2;
                while !taken.insert(id.clone()) {
                    id = format!("{name}_{copy}");
                    copy += 1;
                }
                let untitled = self.maps.entry(UNTITLED.to_owned()).or_default();
                untitled.data.section_mut(section).push((id, object));
            }
        }
    }

    /// What `mp save` would write.
    fn merged(&self, name: &str) -> Result<Yaml, String> {
        let mut data = match self.maps.get(name) {
            Some(map) => map.data.clone(),
            None if self.library.map_path(name).exists() => self.library.read_map(name)?,
            None => Yaml::default(),
        };
        if let Some(untitled) = self.maps.get(UNTITLED) {
            merge(&mut data, &untitled.data);
            make_ids_unique(&mut data);
        }
        Ok(data)
    }

    /// `mp objimport`: a mesh file as a schematic of triangles.
    pub fn import_mesh(&mut self, args: &[&str]) -> Result<String, String> {
        const USAGE: &str = "Usage: mp objimport <file> [scale] [solid] [noflip] [overwrite]\n\
            file: a .obj in the Schematics folder\n\
            scale: multiplies the size (default 1)\n\
            solid: uses shapes 5 cm thick\n\
            noflip: does not mirror the model\n\
            overwrite: replaces the schematic with this name";
        if args.is_empty() {
            return Err(USAGE.to_owned());
        }
        // Names may contain spaces and end like an option ("house 2"): the longest that is a
        // file wins.
        let meshes = self.library.meshes();
        let mut problem = None;
        let mut chosen = None;
        for split in (1..=args.len()).rev() {
            let name = args[..split].join(" ").to_lowercase();
            let Some(path) = meshes.get(name.strip_suffix(".obj").unwrap_or(&name)) else {
                continue;
            };
            match mesh_options(&args[split..]) {
                Ok(options) => {
                    chosen = Some((path, options));
                    break;
                }
                Err(error) => problem = problem.or(Some(error)),
            }
        }
        let Some((path, (options, overwrite))) = chosen else {
            return Err(problem.unwrap_or_else(|| {
                format!(
                    "Couldn't find an .obj file for \"{}\" in {}",
                    args.join(" "),
                    self.library.schematics().display()
                )
            }));
        };
        let (name, imported) = self.library.import_mesh(path, options, overwrite)?;
        self.replace_changed_schematics();
        let skipped = match imported.skipped {
            0 => String::new(),
            count => format!(" ({count} too thin, left out)"),
        };
        Ok(format!(
            "Created schematic {name}: {} triangles -> {} primitives ({} quads, {} \
             triangles){skipped}. Spawn it with: mp create {name}",
            imported.triangles,
            imported.primitives,
            imported.quads,
            imported.primitives - imported.quads
        ))
    }

    /// `mp merge`: several map files in one.
    pub fn merge(&mut self, output: &str, inputs: &[&str]) -> Result<String, String> {
        checked(output)?;
        if output.eq_ignore_ascii_case(UNTITLED) {
            return Err("This map name is reserved for internal use!".to_owned());
        }
        let mut data = Yaml::default();
        for input in inputs {
            merge(&mut data, &self.library.read_map(input)?);
            make_ids_unique(&mut data);
        }
        self.library.write_map(output, &data)?;
        Ok(format!(
            "You've successfully merged {} maps into one!",
            inputs.len()
        ))
    }

    /// `mp diff`: what saving to `name` would change in its file.
    pub fn diff(&self, name: Option<&str>) -> Result<String, String> {
        let name = match name {
            Some(name) => name,
            None => {
                let loaded: Vec<&String> = self.maps.keys().filter(|n| *n != UNTITLED).collect();
                match *loaded {
                    [name] => name.as_str(),
                    [] => return Err("No map is loaded. Usage: mp diff <map>".to_owned()),
                    _ => return Err("More than one map is loaded. Usage: mp diff <map>".to_owned()),
                }
            }
        };
        checked(name)?;
        let new = self.merged(name)?;
        let old = if self.library.map_path(name).exists() {
            self.library.read_map(name)?
        } else {
            Yaml::default()
        };
        let mut lines = Vec::new();
        let object = |data: &Yaml, section: &str, id: &str| {
            data.get(section)
                .and_then(|objects| objects.get(id))
                .cloned()
        };
        for (section, objects) in new.entries() {
            for (id, entry) in objects.entries() {
                match object(&old, section, id) {
                    None => lines.push(format!("\n<color=green>+ {section} {id}</color>")),
                    Some(before) if before != *entry => lines.push(format!(
                        "\n<color=yellow>~ {section} {id}</color>{}",
                        fields::changes(section, &before, entry)
                    )),
                    Some(_) => {}
                }
            }
        }
        for (section, objects) in old.entries() {
            for (id, _) in objects.entries() {
                if object(&new, section, id).is_none() {
                    lines.push(format!("\n<color=red>- {section} {id}</color>"));
                }
            }
        }
        if lines.is_empty() {
            return Ok(format!("{name} has no unsaved changes."));
        }
        Ok(format!("Unsaved changes of {name}:{}", lines.concat()))
    }
}

/// Objects are known by their id alone, while a file may use one id in several sections. All but the
/// first get a number. Teleports come first, because others name them as their targets.
pub(super) fn make_ids_unique(data: &mut Yaml) {
    let mut taken = HashSet::new();
    let (first, rest): (Vec<&str>, Vec<&str>) = map::SECTIONS
        .iter()
        .partition(|&&section| section == "teleports");
    let used: HashSet<String> = data
        .entries()
        .iter()
        .flat_map(|(_, objects)| objects.entries())
        .map(|(id, _)| id.clone())
        .collect();
    for section in first.into_iter().chain(rest) {
        if data.get(section).is_none() {
            continue;
        }
        for (id, _) in data.section_mut(section) {
            if !taken.insert(id.clone()) {
                let free = (2..)
                    .map(|copy| format!("{id}_{copy}"))
                    .find(|free| !used.contains(free) && !taken.contains(free))
                    .expect("there is always a next number");
                taken.insert(free.clone());
                *id = free;
            }
        }
    }
}
