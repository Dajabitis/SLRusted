//! The maps in use and their objects: loading, saving, showing and the actions of `config.yml`.

pub(crate) mod edit;
mod fields;
pub(crate) mod gameplay;
mod indicators;
pub(crate) mod live;
mod lockers;
mod notes;
pub(crate) mod rooms;
pub(crate) mod scene;
pub(crate) mod tool_gun;

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use rand::Rng;

use crate::files::config::Config;
use crate::files::library::{Library, checked};
use crate::files::map::{self, Body};
use crate::files::obj;
use crate::files::yaml::Yaml;
use crate::math::{Vec3, add, conjugate, euler_angles, multiply};
use crate::object::{Catalog, Content, Placement, SMOOTHING};
use live::{Live, Part, Spawned, Spawner, Work};
use notes::{Notes, Shown};
use rooms::{RoomFrame, frames};
use scene::Scene;
use scene::culling::View;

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

/// The map `mp create` edits until it is saved under a name.
pub const UNTITLED: &str = "Untitled";
/// Whoever edits: a connection.
pub type User = i32;

#[derive(Debug, Default)]
struct LoadedMap {
    data: Yaml,
    dirty: bool,
    /// Of the file it was loaded from.
    time: Option<SystemTime>,
    live: Vec<Live>,
}

/// What `config.yml` has actions for, as it is now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Round {
    pub started: bool,
    pub decontaminating: bool,
    /// The warhead counts down.
    pub warhead: bool,
    pub detonated: bool,
}

/// Seconds between looks at the files of loaded maps.
const LOOK_INTERVAL: f64 = 1.0;

#[derive(Debug, Default)]
pub struct MapEditor {
    library: Library,
    maps: BTreeMap<String, LoadedMap>,
    rooms: Vec<RoomFrame>,
    has_facility: bool,
    catalog: Catalog,
    spawner: Spawner,
    /// Every object shows its indicator, not only those just created.
    marks: bool,
    users: HashMap<User, edit::UserState>,
    guns: HashMap<u16, usize>,
    /// Who stands in which teleport: object id and room.
    inside: HashSet<(String, usize, User)>,
    teleported: HashMap<(String, User), f64>,
    config: Config,
    /// When map files are looked at again.
    next_look: f64,
    /// Console commands of actions, for the server to run.
    commands: Vec<String>,
    /// Remote Admin commands of schematics, and whose doing they are.
    block_commands: Vec<(String, Option<User>)>,
    /// Problems of running schematics that were reported.
    warned: HashSet<String>,
    steps: VecDeque<String>,
    resume_at: f64,
    seen: Round,
    opened: bool,
    /// Why spawns failed, with counts, until reported.
    failures: BTreeMap<String, usize>,
    messages: Vec<String>,
}

/// The editor's folder in the application folder, and its name before.
const FOLDER: &str = "MapEditor";
const OLD_FOLDER: &str = "ProjectMER";

impl MapEditor {
    /// Opens the editor in the application folder. A folder with the old name gets the new one.
    pub fn open_in(app_folder: &Path) -> Self {
        let root = app_folder.join(FOLDER);
        let old = app_folder.join(OLD_FOLDER);
        if !old.is_dir() {
            return Self::open_with_readme(root);
        }
        if root.exists() {
            let mut editor = Self::open_with_readme(root);
            editor.messages.push(format!(
                "The {OLD_FOLDER} folder is not read, move its files to {FOLDER}"
            ));
            return editor;
        }
        match std::fs::rename(&old, &root) {
            Ok(()) => {
                let mut editor = Self::open_with_readme(root);
                editor
                    .messages
                    .push(format!("Renamed the {OLD_FOLDER} folder to {FOLDER}"));
                editor
            }
            Err(e) => {
                let mut editor = Self::open(old);
                editor.messages.push(format!(
                    "Could not rename the {OLD_FOLDER} folder to {FOLDER}: {e}"
                ));
                editor
            }
        }
    }

    fn open_with_readme(root: PathBuf) -> Self {
        let mut editor = Self::open(root);
        let readme = editor.library.root.join("README.md");
        if !readme.exists()
            && let Err(e) = std::fs::write(&readme, include_str!("files/README.md"))
        {
            editor.messages.push(format!("{}: {e}", readme.display()));
        }
        editor
    }

    /// Opens (and creates) the editor's folder. Problems are reported by the first update.
    pub fn open(root: PathBuf) -> Self {
        let library = Library::new(root);
        let mut editor = Self::default();
        let ready = std::fs::create_dir_all(library.maps())
            .and_then(|()| std::fs::create_dir_all(library.schematics()))
            .map_err(|e| e.to_string())
            .and_then(|()| Config::open(&library.root.join("config.yml")));
        match ready {
            Ok((config, problems)) => {
                editor.config = config;
                let problems = problems.into_iter();
                let messages = problems.map(|p| format!("config.yml: {p}"));
                editor.messages.extend(messages);
            }
            Err(e) => editor
                .messages
                .push(format!("{}: {e}", library.root.display())),
        }
        editor.library = library;
        editor
    }

    /// `mp list`.
    pub fn list(&self) -> String {
        let mut names = self.library.map_names();
        names.extend(
            self.maps
                .keys()
                .filter(|name| !names.contains(name))
                .cloned()
                .collect::<Vec<_>>(),
        );
        let mut out = String::from("\nList of maps:");
        for name in names {
            let state = match self.maps.get(&name) {
                Some(map) if map.dirty => "loaded, not saved",
                Some(_) => "loaded, saved",
                None => "unloaded",
            };
            out.push_str(&format!("\n- {name} ({state})"));
        }
        out.push_str("\n\nList of schematics:");
        for name in self.library.schematic_names() {
            out.push_str(&format!("\n- {name}"));
        }
        out.push_str(&format!("\n\nFolder: {}", self.library.root.display()));
        out
    }

    /// The rooms and names of this round's facility.
    pub fn set_facility(&mut self, rooms: Vec<RoomFrame>, catalog: Catalog) {
        self.rooms = rooms;
        self.catalog = catalog;
        self.has_facility = true;
    }

    pub fn has_facility(&self) -> bool {
        self.has_facility
    }

    pub fn load(&mut self, name: &str) -> Result<String, String> {
        let time = self.library.map_time(name);
        let mut data = self.library.read_map(name)?;
        make_ids_unique(&mut data);
        self.unload(name);
        // Its schematics look for the objects separated from them.
        self.maps.insert(
            name.to_owned(),
            LoadedMap {
                data: data.clone(),
                time,
                ..LoadedMap::default()
            },
        );
        let mut notes = Notes::default();
        for (section, objects) in data.entries() {
            if !map::SECTIONS.contains(&section.as_str()) && !objects.entries().is_empty() {
                *notes.skipped.entry(section.clone()).or_default() += objects.entries().len();
            }
        }
        for section in map::SECTIONS {
            for (id, entry) in data.get(section).map(Yaml::entries).unwrap_or_default() {
                match self.show(name, section, id, entry) {
                    Ok(shown) => notes.add(shown),
                    Err(e) => notes.problems.push(e),
                }
            }
        }
        Ok(format!("{name} map has been loaded!{notes}"))
    }

    /// Brings what the world has of one map object in line with its entry.
    fn show(&mut self, map: &str, section: &str, id: &str, entry: &Yaml) -> Result<Shown, String> {
        let (anchor, body) = map::object(section, entry).map_err(|e| format!("{id}: {e}"))?;
        let schematic = match &body {
            Body::Schematic(name) => Some(self.library.read_schematic(name)?),
            _ => None,
        };
        let frames: Vec<_> = frames(&anchor, &self.rooms)
            .into_iter()
            .map(|room| room.child(anchor.position, anchor.rotation, anchor.scale))
            .collect();
        let mut shown = Shown {
            rooms: frames.len(),
            ..Shown::default()
        };
        let mut placements = Vec::new();
        let actions = self.config.action_enabled;
        let mut scenes = Vec::new();
        let old = self.maps.get(map);
        let old = old.and_then(|map| map.live.iter().find(|live| live.id == id));
        // Moving an object must not change what is there.
        let seed = old.map_or_else(rand::random, |live| live.seed);
        if let Some(schematic) = &schematic {
            // One that is only moved goes on with what it was doing.
            let live = self.maps.get_mut(map);
            let live = live.and_then(|map| map.live.iter_mut().find(|live| live.id == id));
            if let Some(live) = live
                && live.scenes.len() == frames.len()
                && live
                    .schematic
                    .as_ref()
                    .is_some_and(|s| Arc::ptr_eq(s, schematic))
            {
                scenes = std::mem::take(&mut live.scenes);
                for (scene, at) in scenes.iter_mut().zip(&frames) {
                    scene.place(*at);
                    placements.extend(scene.placements(placements.len()));
                }
            }
        }
        let moved = !scenes.is_empty();
        for (room, &at) in frames.iter().enumerate().filter(|_| !moved) {
            let single = |content: Content, position: Vec3| Placement {
                content,
                position,
                rotation: at.rotation,
                scale: anchor.scale,
                smoothing: SMOOTHING,
                is_static: false,
                hidden: false,
                parent: None,
            };
            match &body {
                Body::Object(content) => placements.push(single(content.clone(), at.position)),
                Body::Items {
                    items,
                    count,
                    chance,
                    radius,
                    locked,
                } => {
                    let mut rng = rand::thread_rng();
                    for _ in 0..*count {
                        let item = pick(items, &mut rng);
                        // `Random.insideUnitCircle`: uniform over the disc.
                        let turn = rng.gen_range(0.0..std::f32::consts::TAU);
                        let reach = radius.max(0.0) * rng.gen_range(0.0f32..1.0).sqrt();
                        let offset = [reach * turn.cos(), 0.0, reach * turn.sin()];
                        let content = Content::Pickup {
                            item: item.to_owned(),
                            chance: *chance,
                            locked: *locked,
                        };
                        placements.push(single(content, add(at.position, offset)));
                    }
                }
                Body::Schematic(_) => {
                    let schematic = schematic.as_ref().expect("read above");
                    let mut scene = schematic.is_lively(actions).then(|| Scene::new(at));
                    schematic.place(
                        at,
                        clutter_seed(seed, room),
                        |visit| {
                            let separate = self.config.backward_compatibility
                                && visit.placement.as_ref().is_some_and(|placement| {
                                    map::separate(&placement.content).is_some()
                                        && self.object(visit.name).is_some()
                                });
                            match &mut scene {
                                Some(scene) => scene.add(&visit, !separate, actions),
                                None if separate => {}
                                None => placements.extend(visit.placement),
                            }
                        },
                        &mut shown.skipped,
                    );
                    if let Some(mut scene) = scene {
                        scene.absent = schematic.ids().filter(|id| !scene.knows(*id)).collect();
                        scene.start();
                        placements.extend(scene.placements(placements.len()));
                        scenes.push(scene);
                    }
                }
                Body::PlayerSpawn { .. } | Body::Teleport { .. } => {}
            }
        }
        shown.spawned = match body {
            Body::PlayerSpawn { .. } | Body::Teleport { .. } => frames.len(),
            _ => placements.len(),
        };
        let live = &mut self.maps.entry(map.to_owned()).or_default().live;
        let index = live.iter().position(|l| l.id == id).unwrap_or_else(|| {
            live.push(Live {
                id: id.to_owned(),
                ..Live::default()
            });
            live.len() - 1
        });
        let live = &mut live[index];
        live.frames = frames;
        live.object = Some(body);
        live.scale = anchor.scale;
        live.scenes = scenes;
        live.seed = seed;
        live.schematic = schematic;
        self.spawner
            .replace(map, id, Part::Body, &mut live.body, placements);
        self.show_marks(map, id);
        Ok(shown)
    }

    fn show_marks(&mut self, map: &str, id: &str) {
        let Some(live) = self
            .maps
            .get_mut(map)
            .and_then(|m| m.live.iter_mut().find(|l| l.id == id))
        else {
            return;
        };
        let marks = match &live.object {
            Some(body) if self.marks || live.marked => {
                indicators::of(body, &live.frames, live.scale, &self.catalog)
            }
            _ => Vec::new(),
        };
        self.spawner
            .replace(map, id, Part::Marks, &mut live.marks, marks);
    }

    /// `mp indicators`.
    pub fn toggle_indicators(&mut self) -> &'static str {
        let shown = self
            .maps
            .values()
            .any(|map| map.live.iter().any(|live| !live.marks.is_empty()));
        self.marks = !shown;
        let mut ids = Vec::new();
        for (name, map) in &mut self.maps {
            for live in &mut map.live {
                live.marked = false;
                ids.push((name.clone(), live.id.clone()));
            }
        }
        for (map, id) in ids {
            self.show_marks(&map, &id);
        }
        if shown {
            "Removed all indicators!"
        } else {
            "Indicators have been shown!"
        }
    }

    pub fn unload(&mut self, name: &str) -> bool {
        let Some(map) = self.maps.remove(name) else {
            return false;
        };
        for live in map.live {
            self.spawner.retire(name, live);
        }
        true
    }

    pub fn unload_all(&mut self) {
        for name in self.maps.keys().cloned().collect::<Vec<_>>() {
            self.unload(&name);
        }
    }

    fn body_of(&self, map: &str, id: &str) -> Option<&live::Group> {
        let live = &self.maps.get(map)?.live;
        live.iter()
            .find(|live| live.id == id)
            .map(|live| &live.body)
    }

    /// The map object a spawned toy belongs to.
    pub fn owner_of(&self, toy: u32) -> Option<&str> {
        self.maps
            .values()
            .flat_map(|map| &map.live)
            .find(|live| live.body.has(toy) || live.marks.has(toy))
            .map(|live| live.id.as_str())
    }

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

    /// Runs the configured actions that are due, then hands out this tick's work.
    pub fn work(&mut self, round: Round, now: f64) -> Work {
        let seen = std::mem::replace(&mut self.seen, round);
        let happened = [
            !std::mem::replace(&mut self.opened, true),
            round.started && !seen.started,
            round.decontaminating && !seen.decontaminating,
            round.warhead && !seen.warhead,
            seen.warhead && !round.warhead && !round.detonated,
            round.detonated && !seen.detonated,
        ];
        let config = &self.config;
        let actions = [
            &config.on_waiting_for_players,
            &config.on_round_started,
            &config.on_lcz_decontamination_started,
            &config.on_warhead_started,
            &config.on_warhead_stopped,
            &config.on_warhead_detonated,
        ];
        let due = happened.into_iter().zip(actions);
        let due: Vec<_> = due
            .filter(|(happened, _)| *happened)
            .flat_map(|(_, actions)| actions.clone())
            .collect();
        self.queue_actions(&due);
        if self.config.enable_file_system_watcher && now >= self.next_look {
            self.next_look = now + LOOK_INTERVAL;
            self.reload_changed_files();
        }
        while now >= self.resume_at
            && let Some(step) = self.steps.pop_front()
        {
            self.run(&step, now);
        }
        self.spawner.take(&self.maps)
    }

    /// `ProjectMER.OnMapFileChanged`.
    fn reload_changed_files(&mut self) {
        let library = &self.library;
        let changed: Vec<_> = self
            .maps
            .iter_mut()
            .filter_map(|(name, map)| {
                let time = map.time.and_then(|_| library.map_time(name))?;
                (map.time.replace(time) != Some(time)).then(|| (name.clone(), map.dirty))
            })
            .collect();
        for (name, dirty) in changed {
            let message = if dirty {
                format!("{name}.yml changed, but the map has unsaved changes and was not reloaded")
            } else {
                self.load(&name).unwrap_or_else(|e| e)
            };
            self.messages.push(message);
        }
    }

    /// Whether [`MapEditor::run_schematics`] needs to know where players look from.
    pub fn has_zones(&self) -> bool {
        let mut live = self.maps.values().flat_map(|map| &map.live);
        live.any(|live| live.scenes.iter().any(Scene::has_zones))
    }

    /// Runs the animations, triggers, actions and culling zones of the schematics in use. `players` are
    /// alive, `views` are of everyone.
    pub fn run_schematics(&mut self, players: &[(User, Vec3)], views: &[(User, View)], now: f64) {
        for live in self.maps.values_mut().flat_map(|map| &mut map.live) {
            for scene in &mut live.scenes {
                for (part, to) in scene.tick(players, views, now) {
                    self.spawner.update(&mut live.body, part, to);
                }
                for (part, change) in scene.doors.drain(..) {
                    self.spawner.change_door(&mut live.body, part, change);
                }
                for part in scene.removed.drain(..) {
                    self.spawner.remove(&mut live.body, part);
                }
                for (part, user, shown) in scene.sights.drain(..) {
                    self.spawner.show_to(&live.body, part, user, shown);
                }
                self.block_commands.append(&mut scene.commands);
                for problem in scene.messages.drain(..) {
                    let name = match &live.object {
                        Some(Body::Schematic(name)) => name.as_str(),
                        _ => "",
                    };
                    let message = format!("schematic {name}: {problem}");
                    // Triggers and buttons would repeat it forever.
                    if self.warned.insert(message.clone()) {
                        self.messages.push(message);
                    }
                }
            }
        }
    }

    /// The schematic a spawned toy is part of, and its place there.
    fn scene_of(&mut self, toy: u32) -> Option<(&mut Scene, usize)> {
        let live = self.maps.values_mut().flat_map(|map| &mut map.live);
        live.filter(|live| !live.scenes.is_empty())
            .find_map(|live| {
                let part = live.body.part_of(toy)?;
                let scene = live.scenes.iter_mut().find(|scene| scene.has(part))?;
                Some((scene, part))
            })
    }

    /// Whether a player with these `DoorPermissionFlags` may use a button.
    pub fn allows(&mut self, toy: u32, held: u16) -> bool {
        self.scene_of(toy)
            .is_none_or(|(scene, part)| scene.allows(part, held))
    }

    /// An `InvisibleInteractableToy` tells what a player does with it.
    pub fn use_button(&mut self, toy: u32, event: &str, user: User, held: u16, now: f64) {
        if let Some((scene, part)) = self.scene_of(toy) {
            scene.use_button(part, event, user, held, now);
        }
    }

    /// Remote Admin commands of blocks, and whose doing they are.
    pub fn take_block_commands(&mut self) -> Vec<(String, Option<User>)> {
        std::mem::take(&mut self.block_commands)
    }

    /// Whether blocks may not run a command with this name.
    pub fn is_banned_for_blocks(&self, command: &str) -> bool {
        let banned = &self.config.banned_commands_for_actions;
        banned.iter().any(|name| name.eq_ignore_ascii_case(command))
    }

    /// Console commands the actions asked for.
    pub fn take_commands(&mut self) -> Vec<String> {
        std::mem::take(&mut self.commands)
    }

    /// Whether [`MapEditor::work`] has anything to do.
    pub fn is_idle(&self, round: Round) -> bool {
        self.opened
            && self.seen == round
            && !self.config.enable_file_system_watcher
            && self.steps.is_empty()
            && self.spawner.is_idle()
            && self.messages.is_empty()
    }

    /// An object was spawned again under another net id.
    pub fn renumbered(&mut self, old: u32, new: u32) {
        // One that was deleted meanwhile is only in the queue.
        self.spawner.renumber(old, new);
        for live in self.maps.values_mut().flat_map(|map| &mut map.live) {
            if live.body.renumber(old, new) {
                if let Some(part) = live.body.part_of(new) {
                    self.spawner.show_spawned(live, part);
                }
                return;
            }
            if live.marks.renumber(old, new) {
                return;
            }
        }
    }

    /// Records the outcome of every placement of `work`, in order. Returns console messages.
    pub fn finish(&mut self, work: Work, results: Vec<Spawned>) -> Vec<String> {
        for ((job, _), result) in work.jobs.into_iter().zip(results) {
            if let Spawned::Failed(e) = &result {
                *self.failures.entry(e.clone()).or_default() += 1;
            }
            self.spawner.landed(&mut self.maps, &job, result);
        }
        if self.spawner.nothing_queued() {
            for (reason, count) in std::mem::take(&mut self.failures) {
                self.messages
                    .push(format!("{count} objects not spawned: {reason}"));
            }
        }
        std::mem::take(&mut self.messages)
    }

    fn queue_actions(&mut self, actions: &[String]) {
        for action in actions {
            let mut verb = String::new();
            let mut rest = Some(action.as_str());
            while let Some(text) = rest {
                let first = text.split_once(':').map_or("", |(verb, _)| verb.trim());
                if ["console", "cs"]
                    .iter()
                    .any(|v| first.eq_ignore_ascii_case(v))
                {
                    // A command may have commas and colons of its own.
                    let (_, command) = text.split_once(':').unwrap_or_default();
                    self.steps.push_back(format!("console:{}", command.trim()));
                    break;
                }
                let part = match text.split_once(',') {
                    Some((part, after)) => {
                        rest = Some(after);
                        part
                    }
                    None => {
                        rest = None;
                        text
                    }
                };
                // `load:A,B` repeats the verb for B.
                let argument = match part.split_once(':') {
                    Some((v, argument)) => {
                        verb = v.trim().to_ascii_lowercase();
                        argument
                    }
                    None => part,
                };
                self.steps.push_back(format!("{verb}:{}", argument.trim()));
            }
        }
    }

    fn run(&mut self, step: &str, now: f64) {
        let (verb, argument) = step.split_once(':').unwrap_or((step, ""));
        let choices: Vec<&str> = argument.split('|').filter(|c| !c.is_empty()).collect();
        let pattern = match choices.len() {
            0 => "",
            n => choices[rand::thread_rng().gen_range(0..n)].trim(),
        };
        match verb {
            "load" | "l" => {
                let names: Vec<_> = self
                    .library
                    .map_names()
                    .into_iter()
                    .filter(|name| matches(pattern, name))
                    .collect();
                if names.is_empty() {
                    self.messages.push(format!("no map matches \"{pattern}\""));
                }
                for name in names {
                    let message = self.load(&name).unwrap_or_else(|e| e);
                    self.messages.push(message);
                }
            }
            "unload" | "unl" => {
                for name in self.maps.keys().cloned().collect::<Vec<_>>() {
                    if matches(pattern, &name) {
                        self.unload(&name);
                    }
                }
            }
            "console" => self.commands.push(argument.to_owned()),
            "wait" | "w" if argument.parse::<u32>().is_ok() => {
                let ms = argument.parse::<u32>().unwrap_or(0);
                self.resume_at = now + f64::from(ms) / 1000.0;
            }
            _ => self.messages.push(format!("unknown action \"{step}\"")),
        }
    }
}

/// Every room a schematic is in has its own `Clutter`.
fn clutter_seed(seed: u64, room: usize) -> u64 {
    seed.wrapping_add((room as u64) << 48)
}

/// Adds a map's objects to another's; the same id is replaced.
fn merge(data: &mut Yaml, from: &Yaml) {
    for (section, objects) in from.entries() {
        let target = data.section_mut(section);
        for (id, object) in objects.entries() {
            match target.iter_mut().find(|(key, _)| key == id) {
                Some((_, old)) => *old = object.clone(),
                None => target.push((id.clone(), object.clone())),
            }
        }
    }
}

/// Objects are known by their id alone, while a file may use one id in several sections. All but the
/// first get a number. Teleports come first, because others name them as their targets.
fn make_ids_unique(data: &mut Yaml) {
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

/// `PickItemType`: weighted; the list is never empty.
fn pick<'a>(items: &'a [(String, f32)], rng: &mut impl Rng) -> &'a str {
    let total: f32 = items.iter().map(|(_, weight)| weight).sum();
    let mut roll = rng.gen_range(0.0..1.0) * total;
    for (item, weight) in items {
        roll -= weight;
        if roll < 0.0 {
            return item;
        }
    }
    &items[items.len() - 1].0
}

/// `*` and `?` wildcards over a whole name.
fn matches(pattern: &str, name: &str) -> bool {
    let regex = regex::escape(pattern)
        .replace("\\*", ".*")
        .replace("\\?", ".");
    regex::Regex::new(&format!("^{regex}$")).is_ok_and(|r| r.is_match(name))
}

#[cfg(test)]
mod tests;
